//! One screen of it: its surface and what is drawn there.

use std::time::Instant;

use chrono::Local;
use smithay_client_toolkit::shell::{WaylandSurface, wlr_layer::LayerSurface};
use wayland_client::protocol::{wl_output::WlOutput, wl_surface::WlSurface};
use wayland_protocols::wp::{
    fractional_scale::v1::client::wp_fractional_scale_v1::WpFractionalScaleV1,
    viewporter::client::wp_viewport::WpViewport,
};

use super::{Face, Playing, SHADOW, Sea, Settings, pace::Pace, span::Placed};
use crate::{
    gpu::{Beat, Gpu, Painter, Presented, Turn, Waves},
    lock::{Clock, Pen, Spot, paint},
    theme::{CRUST, SUBTEXT1, TEXT},
};

pub struct Screen {
    pub output: WlOutput,
    /// Dropped before the surface it draws on.
    pub window: Option<wgpu::Surface<'static>>,
    pub layer: LayerSurface,
    pub fractional: Option<(WpViewport, WpFractionalScaleV1)>,
    /// Its left and top among the others.
    pub position: (i32, i32),
    /// Logical pixels; none before the compositor says.
    pub size: (u32, u32),
    pub scale: f32,
    pub turn: Turn,
    pub beat: Beat,
    pub pace: Pace,
}

/// What every screen shows the same of.
pub struct Shared {
    pub settings: Settings,
    pub sea: Sea,
    pub clock: Clock,
}

impl Screen {
    pub fn surface(&self) -> &WlSurface {
        self.layer.wl_surface()
    }

    pub fn placed(&self) -> Placed {
        (self.position, self.logical())
    }

    fn logical(&self) -> (f32, f32) {
        (self.size.0 as f32, self.size.1 as f32)
    }

    /// Sets it up for its size and scale, as either changes.
    pub fn fit(&mut self, gpu: &Gpu) {
        if self.size.0 == 0 || self.size.1 == 0 {
            return;
        }
        if self.window.is_none() {
            match gpu.surface(self.surface()) {
                Ok(window) => self.window = Some(window),
                Err(error) => tracing::error!("{error}"),
            }
        }
        if let Some((viewport, _)) = &self.fractional {
            viewport.set_destination(self.size.0 as i32, self.size.1 as i32);
        }
        if let Some(window) = &self.window {
            let side = |side: u32| ((side as f32 * self.scale).round() as u32).max(1);
            gpu.configure(window, side(self.size.0), side(self.size.1));
        }
    }

    pub fn due(&self, now: Instant) -> bool {
        self.window.is_some() && self.turn.ready() && self.pace.due() <= now
    }

    /// `scene` is its part of the whole, in its pixels.
    pub fn frame(
        &mut self,
        shared: &mut Shared,
        (playing, scene): (&Playing, [f32; 4]),
        (gpu, waves, painter): (&Gpu, &Waves, &mut Painter),
    ) {
        let drawn_at = Instant::now();
        let now = drawn_at + self.beat.ahead();
        let elapsed = playing.elapsed_at(now);
        let settings = &shared.settings;
        let come = settings.come(elapsed);
        let mut look = shared.sea.at(settings.gone(elapsed), scene);
        look.shown = come;
        let size = self.logical();
        let mut sprites = Vec::new();
        if settings.clock {
            shared.clock.tick(&Local::now(), Some(now));
            let face = Face::at(size, elapsed, settings.clock_drift);
            let mut pen = Pen {
                painter,
                gpu,
                scale: self.scale,
                out: &mut sprites,
            };
            let dark = paint(CRUST, come * SHADOW);
            for (under, time, date) in [
                (true, dark, dark),
                (false, paint(TEXT, come), paint(SUBTEXT1, come)),
            ] {
                let spot = |at| {
                    let spot = Spot::still(at);
                    if under { spot.shadow(face.k) } else { spot }
                };
                let (at, size) = (spot(face.time), (face.time_size, 400.0));
                shared
                    .clock
                    .draw(size, 1.0, at, time, (face.k, now), &mut pen);
                let (at, size) = (spot(face.date), (face.date_size, 400.0));
                shared.clock.draw_date(size, 1.0, at, date, &mut pen);
            }
        }
        let Some(window) = &self.window else {
            return;
        };
        let ground = paint(CRUST, settings.opacity.clamp(0.0, 1.0) * come);
        let shown = gpu.draw_over(
            window,
            &sprites,
            self.scale,
            [size.0, size.1],
            &mut |encoder, target| waves.draw(encoder, target, Some(ground), &look),
        );
        self.pace.drawn(drawn_at);
        match shown {
            Presented::Shown => return,
            Presented::Skipped => {}
            Presented::Outdated => self.fit(gpu),
            Presented::Lost => self.window = None,
        }
        self.turn.missed(drawn_at);
    }
}
