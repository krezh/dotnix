//! A surface over the session for the glass to go back on once the screen is unlocked, so all under
//! it is live again at once. Clicks and keys pass through it.

use smithay_client_toolkit::{
    compositor::{CompositorState, Region},
    shell::{
        WaylandSurface,
        wlr_layer::{Anchor, KeyboardInteractivity, LayerSurface},
    },
};
use wayland_client::protocol::wl_surface::WlSurface;

use super::screen::Scaled;
use crate::gpu::Gpu;

/// What compositors know it by.
pub const NAMESPACE: &str = "island-lock";

/// Put up empty as the screen is locked, so however the compositor brings surfaces in is long over
/// once it is needed.
pub struct Overlay {
    pub window: Option<wgpu::Surface<'static>>,
    pub scaled: Scaled,
    pub layer: LayerSurface,
    size: (u32, u32),
    pixels: (u32, u32),
}

impl Overlay {
    pub fn new(layer: LayerSurface, scaled: Scaled, compositor: &CompositorState) -> Self {
        layer.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
        layer.set_exclusive_zone(-1);
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        if let Ok(nowhere) = Region::new(compositor) {
            layer
                .wl_surface()
                .set_input_region(Some(nowhere.wl_region()));
        }
        layer.commit();
        Self {
            window: None,
            scaled,
            layer,
            size: (0, 0),
            pixels: (0, 0),
        }
    }

    pub fn surface(&self) -> &WlSurface {
        self.layer.wl_surface()
    }

    /// The compositor gave it its size: shows nothing there, in as few pixels as will do.
    pub fn fit(&mut self, gpu: &Gpu, size: (u32, u32), pixels: (u32, u32)) {
        // Told again and again as the surfaces beside it come, and setting it up takes a frame.
        if self.window.is_some() && (self.size, self.pixels) == (size, pixels) {
            return;
        }
        self.size = size;
        self.pixels = pixels;
        if self.window.is_none() {
            self.window = gpu.surface(self.surface()).ok();
        }
        let Some(window) = &self.window else {
            return;
        };
        let (width, height) = match &self.scaled {
            Some((viewport, _)) => {
                viewport.set_destination(size.0 as i32, size.1 as i32);
                (1, 1)
            }
            None => pixels,
        };
        gpu.configure(window, width, height);
        gpu.draw(window, &[], 1.0);
    }

    /// Whether it can take over from a lock `size` big.
    pub fn covers(&self, size: (u32, u32)) -> bool {
        self.window.is_some() && self.size == size
    }
}
