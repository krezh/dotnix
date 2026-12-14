//! One screen under the lock: its surface, the picture behind the glass and when it draws next.

use std::time::{Duration, Instant};

use smithay_client_toolkit::session_lock::SessionLockSurface;
use wayland_client::protocol::{wl_output::WlOutput, wl_surface::WlSurface};
use wayland_protocols::wp::{
    fractional_scale::v1::client::wp_fractional_scale_v1::WpFractionalScaleV1,
    viewporter::client::wp_viewport::WpViewport,
};

use super::{
    overlay::Overlay,
    papers::Papers,
    saver::Saver,
    view::{Shared, View},
};
use crate::gpu::{Backdrop, Beat, Canvas, Gpu, Painter, Presented, Scene, Sprite, Turn, Waves};

/// Longer gaps between frames move things no further than this.
const MAX_STEP: Duration = Duration::from_millis(34);
/// How long the screen as it was takes to clear, so nothing about taking it over shows.
const CLEARS: Duration = Duration::from_millis(110);
/// And under the screensaver, where only the blurred windows have to.
const SAVER_CLEARS: Duration = Duration::from_millis(260);

/// What draws a surface at a scale that is not whole.
pub type Scaled = Option<(WpViewport, WpFractionalScaleV1)>;

pub struct Screen {
    pub output: WlOutput,
    pub name: String,
    pub surface: WlSurface,
    /// Kept for as long as the surface is the lock's.
    pub lock: Option<SessionLockSurface>,
    pub fractional: Scaled,
    pub window: Option<wgpu::Surface<'static>>,
    /// Where the glass goes back once the screen is unlocked; after that, what the lock drew on.
    pub overlay: Option<Overlay>,
    /// It draws over the session, unlocked, rather than in its place.
    pub over: bool,
    /// Logical pixels; none before the compositor says.
    pub size: (u32, u32),
    pub scale: f32,
    pub canvas: Option<Canvas>,
    /// The screen as it was, less the screensaver's waves, and where its windows were in its pixels.
    pub shot: Option<wgpu::TextureView>,
    pub windows: Vec<[f32; 4]>,
    pub papers: Papers,
    /// What the screensaver was playing, until that has given way.
    pub saver: Option<Saver>,
    /// The waves that flow in the glass, if any do.
    pub flow: Option<Saver>,
    pub view: View,
    /// What lay over the glass in the last frame, and whether that was still changing. It is drawn
    /// anew only while it does, however the glass flows.
    sprites: Vec<Sprite>,
    changed: bool,
    pub turn: Turn,
    pub beat: Beat,
    pub dirty: bool,
    pub last_frame: Option<Instant>,
    shown_since: Option<Instant>,
}

impl Screen {
    pub fn new(
        (output, name): (WlOutput, String),
        surface: WlSurface,
        scale: f32,
        papers: Papers,
        view: View,
    ) -> Self {
        Self {
            output,
            name,
            surface,
            lock: None,
            fractional: None,
            window: None,
            overlay: None,
            over: false,
            size: (0, 0),
            scale,
            canvas: None,
            shot: None,
            windows: Vec::new(),
            papers,
            saver: None,
            flow: None,
            view,
            sprites: Vec::new(),
            changed: true,
            turn: Turn::new(),
            beat: Beat::default(),
            dirty: false,
            last_frame: None,
            shown_since: None,
        }
    }

    pub fn buffer_size(&self) -> (u32, u32) {
        let side = |side: u32| ((side as f32 * self.scale).round() as u32).max(1);
        (side(self.size.0), side(self.size.1))
    }

    /// Sets everything up for its size and scale, as either changes.
    pub fn fit(&mut self, gpu: &Gpu, backdrop: &Backdrop) {
        if self.size.0 == 0 || self.size.1 == 0 {
            return;
        }
        let (width, height) = self.buffer_size();
        if self.window.is_none() {
            match gpu.surface(&self.surface) {
                Ok(window) => self.window = Some(window),
                Err(error) => tracing::error!("{error}"),
            }
        }
        if let Some(window) = &self.window {
            gpu.configure(window, width, height);
        }
        if let Some((viewport, _)) = &self.fractional {
            viewport.set_destination(self.size.0 as i32, self.size.1 as i32);
        }
        self.canvas = Some(backdrop.canvas([width, height], self.shot.clone()));
        self.view.resize((self.size.0 as f32, self.size.1 as f32));
        self.dirty = true;
    }

    /// Whether [`Self::hand_over`] can go ahead.
    pub fn hands_over(&self) -> bool {
        let covers = |overlay: &Overlay| overlay.covers(self.size);
        self.window.is_some() && self.overlay.as_ref().is_some_and(covers)
    }

    /// Makes room on the overlay for what the lock shows.
    pub fn make_ready(&self, gpu: &Gpu) {
        let (width, height) = self.buffer_size();
        if let Some(window) = self
            .overlay
            .as_ref()
            .and_then(|overlay| overlay.window.as_ref())
        {
            gpu.configure(window, width, height);
        }
    }

    /// Draws on the overlay from now on.
    pub fn hand_over(&mut self) {
        let Some(overlay) = &mut self.overlay else {
            return;
        };
        self.surface = overlay.surface().clone();
        std::mem::swap(&mut self.window, &mut overlay.window);
        std::mem::swap(&mut self.fractional, &mut overlay.scaled);
        self.turn = Turn::new();
        self.over = true;
        self.dirty = true;
    }

    fn before(&self, now: Instant) -> f32 {
        if self.shot.is_none() {
            return 0.0;
        }
        self.shown_since.map_or(1.0, |since| {
            let gone = now.saturating_duration_since(since);
            let clears = if self.saver.is_some() {
                SAVER_CLEARS
            } else {
                CLEARS
            };
            (1.0 - gone.as_secs_f32() / clears.as_secs_f32()).max(0.0)
        })
    }

    /// Lets the screensaver give way once nothing but it is left of the screen as it was; whether
    /// it does from now on.
    pub fn rises(&mut self, now: Instant) -> bool {
        let clear = self.shown_since.is_some() && self.before(now) <= 0.0;
        clear && self.view.rise()
    }

    pub fn moving(&self, shared: &mut Shared, now: Instant) -> bool {
        self.flowing().is_some() || self.changing(shared, now)
    }

    /// Whether anything but what flows in the glass moves.
    fn changing(&self, shared: &mut Shared, now: Instant) -> bool {
        self.dirty
            || !self.view.is_settled()
            || self.papers.coming()
            || self.before(now) > 0.0
            || shared.clock.turning(now)
            || (self.view.main && !shared.field.is_settled())
    }

    fn flowing(&self) -> Option<&Saver> {
        self.flow.as_ref().filter(|_| self.view.flows() > 0.0)
    }

    pub fn ready(&self) -> bool {
        self.window.is_some() && self.canvas.is_some() && self.turn.ready()
    }

    pub fn frame(
        &mut self,
        shared: &mut Shared,
        (gpu, backdrop, waves): (&Gpu, &Backdrop, Option<&Waves>),
        painter: &mut Painter,
    ) {
        let drawn_at = Instant::now();
        let now = drawn_at + self.beat.ahead();
        let changing = self.changing(shared, now);
        self.dirty = false;
        let dt = self
            .last_frame
            .map_or(Duration::ZERO, |last| now.saturating_duration_since(last))
            .min(MAX_STEP)
            .as_secs_f32();
        self.last_frame = Some(now);
        self.view.advance(dt, now);
        if self.view.main {
            shared.field.advance(dt, now);
        }
        self.papers.advance(now);
        let before = self.before(now);
        if self.view.melted() >= 1.0 {
            self.saver = None;
        }
        // Once more after it stopped, as the last frame may have caught it on its way.
        if changing || self.changed {
            self.sprites.clear();
            let out = &mut self.sprites;
            self.view.draw(shared, (painter, gpu), self.scale, now, out);
            // The screen as it was shows the screensaver's time too, just where it is now.
            if before > 0.0 && self.saver.is_none() {
                for sprite in &mut self.sprites {
                    *sprite = sprite.faded(1.0 - before);
                }
            }
        }
        self.changed = changing;
        let papers = self.papers.shown(now);
        let scene = Scene {
            papers: &papers,
            windows: &self.windows,
            away: self.view.away(),
            sheet: self.view.sheet(&shared.settings, self.scale),
            flow: self
                .flowing()
                .map(|flow| flow.in_glass(self.scale, self.view.flows(), now)),
            before,
            alone: self.over,
            scale: self.scale,
        };
        let look = self
            .saver
            .as_ref()
            .map(|saver| saver.look(self.scale, self.view.melted(), now));
        let (Some(window), Some(canvas)) = (&self.window, &mut self.canvas) else {
            return;
        };
        let size = [self.size.0 as f32, self.size.1 as f32];
        let shown = gpu.draw_over(
            window,
            &self.sprites,
            self.scale,
            size,
            &mut |encoder, target| {
                backdrop.draw(encoder, target, canvas, &scene);
                if let Some((waves, look)) = waves.zip(look.as_ref()) {
                    waves.draw(encoder, target, None, look);
                }
            },
        );
        match shown {
            Presented::Shown => {
                self.shown_since.get_or_insert(now);
                return;
            }
            Presented::Skipped => {}
            Presented::Outdated => {
                let (width, height) = self.buffer_size();
                gpu.configure(window, width, height);
            }
            Presented::Lost => self.window = None,
        }
        self.dirty = true;
        self.turn.missed(drawn_at);
    }
}
