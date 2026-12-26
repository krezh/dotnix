use std::time::{Duration, Instant};

use smithay_client_toolkit::{
    compositor::{CompositorState, Region},
    shell::wlr_layer::{Layer, LayerSurface},
};
use wayland_client::{Connection, Proxy, QueueHandle};
use wayland_protocols::wp::idle_inhibit::zv1::client::zwp_idle_inhibit_manager_v1::ZwpIdleInhibitManagerV1;

use super::{sizes::DEFAULT_FRAME_TIME, state::Island};
use crate::{
    gpu::{app::EffectState, renderer::Gpu},
    stage::COLLAPSED_LAYER,
};

/// How faded a hiding island is before the compositor stops blurring behind it.
const BLUR_GONE: f32 = 0.35;

impl Island {
    /// Its monitor's refresh rate in millihertz, as the compositor gives it; 0 if it has none.
    pub fn set_refresh_rate(&mut self, millihertz: i32) {
        self.frame_time = u64::try_from(millihertz)
            .ok()
            .filter(|rate| *rate > 0)
            .map_or(DEFAULT_FRAME_TIME, |rate| {
                Duration::from_nanos(1_000_000_000_000 / rate)
            });
    }

    /// Tells what it keeps in the atlas from what the islands on other outputs keep there.
    pub(super) fn owner(&self) -> u32 {
        self.output.id().protocol_id()
    }

    pub fn layer(&self) -> &LayerSurface {
        self.window.native()
    }

    pub fn has_surface(&self) -> bool {
        self.window.drawing().is_some()
    }

    pub fn clear_surface(&mut self) {
        self.window.clear_window();
    }

    pub fn bind_surface(&mut self, gpu: &Gpu) -> Result<(), String> {
        let (width, height) = self.buffer_size();
        let surface = self.window.bind(gpu)?;
        gpu.configure(surface, width, height);
        self.dirty = true;
        Ok(())
    }

    pub fn start_gpu(&mut self, conn: &Connection, size: [f32; 2]) -> Result<Gpu, String> {
        let (width, height) = self.buffer_size();
        let (gpu, surface) = self.window.start_gpu(conn, size)?;
        gpu.configure(surface, width, height);
        self.dirty = true;
        Ok(gpu)
    }

    /// Draws at `scale` from now on.
    pub fn set_scale(&mut self, scale: f32, gpu: Option<&Gpu>) {
        if (scale - self.scale).abs() < f32::EPSILON {
            return;
        }
        self.scale = scale;
        if let (Some(surface), Some(gpu)) = (self.window.drawing(), gpu) {
            let (w, h) = self.buffer_size();
            gpu.configure(surface, w, h);
        }
        self.stale = true;
        self.forget_widgets();
    }

    pub fn buffer_size(&self) -> (u32, u32) {
        let (width, height) = self.stand.size;
        (
            (width * self.scale).round() as u32,
            (height * self.scale).round() as u32,
        )
    }

    pub fn set_screen_height(&mut self, height: f32) {
        if self.screen_h != height {
            self.screen_h = height;
            self.stale = true;
            self.dirty = true;
        }
    }

    /// The compositor gave its surface `size`, its own room or the whole screen.
    pub fn resized(&mut self, (width, height): (u32, u32), gpu: Option<&Gpu>) {
        let size = (width as f32, height as f32);
        if width == 0 || height == 0 || size == self.stand.size {
            return;
        }
        self.stand.size = size;
        if let Some((viewport, _)) = &self.fractional {
            viewport.set_destination(width as i32, height as i32);
        }
        if let (Some(surface), Some(gpu)) = (self.window.drawing(), gpu) {
            let (w, h) = self.buffer_size();
            gpu.configure(surface, w, h);
        }
        self.region = None;
        self.last_frame.get_or_insert_with(Instant::now);
        self.dirty = true;
    }

    /// The atlas was emptied: whatever was laid out from it has to be made again.
    pub fn forget_atlas(&mut self) {
        let active = self.stage.active_layer();
        self.built.retain(|layer, _| Some(*layer) == active);
        self.aura_room = None;
        self.aura_shown = None;
        self.forget_widgets();
        self.stale = true;
        self.dirty = true;
    }

    /// Goes beneath fullscreen windows once nothing of it shows there, so the compositor can put
    /// the window straight on the screen, and back over everything with the frame that shows
    /// something again.
    pub(super) fn sync_layer(&mut self) -> bool {
        let sunk = self.stage.sunk();
        if sunk == self.sunk {
            return false;
        }
        self.sunk = sunk;
        self.layer()
            .set_layer(if sunk { Layer::Top } else { Layer::Overlay });
        tracing::debug!(target: "island::frames", sunk, "layer changed");
        true
    }

    #[tracing::instrument(level = "trace", skip_all)]
    pub(super) fn sync_regions(&mut self, compositor: &CompositorState) {
        let (_, power) = self.look.corner;
        let corner = (self.body_radius(), power);
        let (holes, rows) = self
            .stand
            .regions(self.body, corner, self.scale)
            .unwrap_or_else(|| {
                let dripping = self.drip_shape[2] > 0.01;
                let away = self.body[2] < 1.0 || self.body[3] < 1.0;
                let mut rows = if away {
                    Vec::new()
                } else if self.merge.is_some() || !self.splits.is_empty() || dripping {
                    let merge = self.merge.unwrap_or_default();
                    crate::merge::rows(self.body, corner, merge, &self.splits, self.drip_shape)
                } else {
                    crate::merge::region(crate::merge::pixels_within(self.body), corner)
                };
                rows.extend(crate::merge::piece_rows(&self.glass, power));
                let (x, y) = self.stand.shift(self.scale);
                let (x, y) = (x.round() as i32, y.round() as i32);
                let on_surface = |[left, top, w, h]: [i32; 4]| [left + x, top + y, w, h];
                (
                    self.holes().into_iter().map(on_surface).collect(),
                    rows.into_iter().map(on_surface).collect(),
                )
            });
        // Both go into the key: over a fullscreen window the input stays empty while the blur
        // follows the island closing until it has mostly faded.
        let rows = if self.stage.fading()
            && self.stage.morph.layers[COLLAPSED_LAYER].value() < BLUR_GONE
        {
            Vec::new()
        } else {
            rows
        };
        let mut key = holes.clone();
        key.push([-1; 4]);
        key.extend(rows.iter().copied());
        if self.region.as_ref() == Some(&key) {
            return;
        }
        self.region = Some(key);
        let Ok(region) = Region::new(compositor) else {
            self.region = None;
            return;
        };
        for [x, y, w, h] in &holes {
            region.add(*x, *y, *w, *h);
        }
        self.window
            .surface()
            .set_input_region(Some(region.wl_region()));
        tracing::trace!(
            target: "island::frames",
            rows = rows.len(),
            holes = holes.len(),
            "regions sent"
        );
        #[cfg(feature = "tracy")]
        let blur = self.blur.as_ref().filter(|_| !crate::tracy::no_blur());
        #[cfg(not(feature = "tracy"))]
        let blur = self.blur.as_ref();
        if let Some(effect) = blur
            && let Ok(blur) = Region::new(compositor)
        {
            for [x, y, w, h] in rows {
                blur.add(x, y, w, h);
            }
            effect.set_blur_region(Some(blur.wl_region()));
        }
    }

    /// Where the pointer reaches it, for covers to leave open.
    pub fn holes(&self) -> Vec<[i32; 4]> {
        let body = self.body.map(|value| value.round() as i32);
        let (x, y) = self.panel_at;
        let reaches = self.active_built().into_iter().flat_map(|built| {
            built.reaches.iter().map(move |[left, top, w, h]| {
                [left + x, top + y, *w, *h].map(|value| value.round() as i32)
            })
        });
        let perching = self.stage.perching() && !self.reaching(Instant::now());
        let bubble = self
            .bubble
            .rects()
            .into_iter()
            .filter(|_| !perching)
            .map(|rect| rect.map(|value| value.round() as i32));
        let behind = self
            .bar_behind
            .map(|bar| bar.map(|value| value.round() as i32));
        // Over a fullscreen window the pointer passes through what is kept there to the window.
        std::iter::once(body)
            .filter(|_| !self.stage.hidden() && !perching)
            .chain(
                self.menu
                    .as_ref()
                    .map(|menu| menu.rect.map(|value| value.round() as i32)),
            )
            .chain(reaches)
            .chain(bubble)
            .chain(behind)
            .chain(
                self.piece_holes()
                    .into_iter()
                    .map(|rect| rect.map(|value| value.round() as i32)),
            )
            .collect()
    }

    /// Holds off the screen going idle while `awake`.
    pub fn keep_awake(
        &mut self,
        awake: bool,
        manager: &ZwpIdleInhibitManagerV1,
        handle: &QueueHandle<EffectState>,
    ) {
        if awake == self.inhibitor.is_some() {
            return;
        }
        match self.inhibitor.take() {
            Some(inhibitor) => inhibitor.destroy(),
            None => {
                self.inhibitor = Some(manager.create_inhibitor(self.window.surface(), handle, ()));
            }
        }
    }
}
