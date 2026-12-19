//! Per-output surface management and rendering

use smithay_client_toolkit::shell::wlr_layer::LayerSurface;
use wayland_client::protocol::{wl_callback, wl_output, wl_surface};

use crate::capture::buffer::CapturedImage;
use crate::render::Renderer;

/// Represents a single monitor's overlay surface
pub struct OutputSurface {
    pub name: String,
    pub output: wl_output::WlOutput,
    pub layer_surface: LayerSurface,
    pub surface: wl_surface::WlSurface,
    pub width: u32,
    pub height: u32,
    pub x: i32,
    pub y: i32,
    pub configured: bool,
    pub(super) frames: super::rendering::OverlayFrames,
    pub renderer: Renderer,
    pub frozen_buffer: Option<CapturedImage>,
    /// `frozen_buffer` with the overlay's dim already applied.
    pub frozen_dimmed: Option<CapturedImage>,
    pub last_had_selection: bool,
    pub needs_render: bool,
    pub frame_callback: Option<wl_callback::WlCallback>,
    pub waiting_for_frame: bool,
}
