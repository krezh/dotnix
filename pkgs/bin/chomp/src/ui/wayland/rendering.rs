//! Rendering logic for output surfaces

use anyhow::{Context, Result};
use arrayvec::ArrayVec;
use cairo::{Format, ImageSurface};
use smithay_client_toolkit::shm::{
    Shm,
    slot::{Buffer, Slot, SlotPool},
};
use wayland_client::protocol::wl_shm;

use crate::render::{FrozenFrame, Overlay, Rect, Selection, SelectionHud};

use super::output::OutputSurface;
pub struct DrawState<'a> {
    pub selection: &'a Selection,
    pub is_mode_select: bool,
    pub is_palette_output: bool,
    pub keybinds: &'a crate::config::KeybindsConfig,
    pub mode_select: &'a crate::config::ModeSelectConfig,
    pub is_recording: bool,
    pub supports_window_capture: bool,
    pub replay_status: Option<&'a crate::replay::ReplayStatus>,
    pub replay_configured: bool,
    pub hovered_action: Option<crate::render::PaletteAction>,
    pub selection_hud: SelectionHud,
    pub intro_progress: f64,
}

/// Translates global rectangle coordinates to local output coordinates.
pub fn translate_rect_to_local(rect: Rect, offset_x: i32, offset_y: i32) -> Rect {
    Rect::new(
        rect.x - offset_x,
        rect.y - offset_y,
        rect.width,
        rect.height,
    )
}

/// Creates a local selection from a global rectangle by translating coordinates.
pub fn create_local_selection(global_rect: Rect, offset_x: i32, offset_y: i32) -> Selection {
    let local_rect = translate_rect_to_local(global_rect, offset_x, offset_y);
    Selection::from_rect(local_rect)
}

// Cairo owns the entire pool so no resize can relocate the slot under a live surface.
struct OverlayPixels {
    pool: SlotPool,
    slot: Slot,
}

impl AsMut<[u8]> for OverlayPixels {
    fn as_mut(&mut self) -> &mut [u8] {
        self.pool.raw_data_mut(&self.slot)
    }
}

struct OverlayFrame {
    buffer: Buffer,
    slot: Slot,
    image: ImageSurface,
}

pub(super) fn frame_layout(width: i32, height: i32) -> Result<(i32, usize)> {
    anyhow::ensure!(
        width > 0 && height > 0,
        "Invalid overlay size {width}x{height}"
    );
    let stride = Format::ARgb32.stride_for_width(width as u32)?;
    // SCTK rounds slots up to 64 bytes. The entire pool must fit wl_shm's signed size.
    let size = stride
        .checked_mul(height)
        .and_then(|bytes| bytes.checked_add(63))
        .context("Overlay pool size overflow")?
        & !63;
    Ok((stride, size as usize))
}

impl OverlayFrame {
    fn new(shm: &Shm, width: i32, height: i32) -> Result<Self> {
        let (stride, size) = frame_layout(width, height)?;
        let mut pool = SlotPool::new(size, shm)?;
        let (buffer, _) = pool.create_buffer(width, height, stride, wl_shm::Format::Argb8888)?;
        let pixels = OverlayPixels {
            pool,
            slot: buffer.slot(),
        };
        let image = ImageSurface::create_for_data(pixels, Format::ARgb32, width, height, stride)?;
        Ok(Self {
            slot: buffer.slot(),
            buffer,
            image,
        })
    }
}

#[derive(Default)]
pub(super) struct OverlayFrames {
    // A compositor may still hold both earlier frames when it requests the next.
    frames: ArrayVec<OverlayFrame, 3>,
}

impl OverlayFrames {
    fn acquire(&mut self, shm: &Shm, width: i32, height: i32) -> Result<&mut OverlayFrame> {
        if self
            .frames
            .first()
            .is_some_and(|frame| frame.image.width() != width || frame.image.height() != height)
        {
            self.frames.clear();
        }
        // A frame callback paces rendering; only wl_buffer.release permits reuse.
        if let Some(index) = self
            .frames
            .iter()
            .position(|frame| !frame.slot.has_active_buffers())
        {
            return Ok(&mut self.frames[index]);
        }
        let frame = OverlayFrame::new(shm, width, height)?;
        if self.frames.is_full() {
            // SCTK defers destruction of a displaced busy buffer until release.
            self.frames.remove(0);
        }
        self.frames.push(frame);
        Ok(self.frames.last_mut().unwrap())
    }
}

/// A pending capture needs a transparent commit even if the previous frame is in flight.
pub fn draw_output(
    output: &mut OutputSurface,
    state: Option<&DrawState<'_>>,
    shm: &Shm,
    qh: &wayland_client::QueueHandle<super::App>,
) -> Result<()> {
    if !output.configured || (state.is_some() && output.waiting_for_frame) {
        return Ok(());
    }

    let width = i32::try_from(output.width).context("Surface width overflow")?;
    let height = i32::try_from(output.height).context("Surface height overflow")?;
    let local_selection;
    let overlay = match state {
        None => None,
        Some(state) if state.is_mode_select => {
            if !output.needs_render {
                return Ok(());
            }
            state.is_palette_output.then_some(Overlay::Palette {
                keybinds: state.keybinds,
                style: state.mode_select,
                is_recording: state.is_recording,
                supports_window_capture: state.supports_window_capture,
                replay_status: state.replay_status,
                replay_configured: state.replay_configured,
                hovered_action: state.hovered_action,
                intro_progress: state.intro_progress,
            })
        }
        Some(state) => {
            let bounds = Rect::new(output.x, output.y, width, height);
            let rect = state
                .selection
                .get_rect()
                .filter(|rect| rect.intersects(&bounds));
            if !output.needs_render && rect.is_none() && !output.last_had_selection {
                return Ok(());
            }
            output.last_had_selection = rect.is_some();
            local_selection = rect.map_or_else(Selection::new, |rect| {
                create_local_selection(rect, output.x, output.y)
            });
            Some(Overlay::Selection {
                selection: &local_selection,
                frozen: output.frozen_buffer.as_ref().map(|image| FrozenFrame {
                    image,
                    dimmed: output.frozen_dimmed.as_ref(),
                }),
                hud: state.selection_hud,
            })
        }
    };

    let frame = output.frames.acquire(shm, width, height)?;
    if let Some(overlay) = overlay {
        output.renderer.resize(width, height);
        output.renderer.render(&mut frame.image, overlay)?;
    } else {
        frame.image.data()?.fill(0);
    }
    frame.image.flush();
    frame.image.status()?;

    std::sync::atomic::fence(std::sync::atomic::Ordering::SeqCst);
    frame
        .buffer
        .attach_to(&output.surface)
        .context("Failed to activate overlay buffer")?;
    output.frame_callback = Some(output.surface.frame(qh, ()));
    output.waiting_for_frame = true;
    output.needs_render = state.is_none();
    output.surface.damage_buffer(0, 0, width, height);
    output.surface.commit();
    Ok(())
}
