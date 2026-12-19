//! A drawing surface never leaves the window that owns its Wayland role and display.

use std::ptr::NonNull;

use raw_window_handle::{HasDisplayHandle, RawWindowHandle, WaylandWindowHandle};
use smithay_client_toolkit::{
    session_lock::SessionLockSurface,
    shell::{WaylandSurface, wlr_layer::LayerSurface},
};
use wayland_client::{Connection, Proxy, backend::Backend, protocol::wl_surface::WlSurface};

use super::Gpu;

// Field order matters: release the swapchain before either native handle.
pub struct Window<N = LayerSurface, W = Drawing> {
    drawing: Option<W>,
    native: N,
}

pub struct Drawing {
    surface: wgpu::Surface<'static>,
    _display: Backend,
}

impl<N, W> Window<N, W> {
    pub fn new(native: N) -> Self {
        Self {
            drawing: None,
            native,
        }
    }

    pub fn native(&self) -> &N {
        &self.native
    }

    pub fn clear_window(&mut self) {
        self.drawing = None;
    }

    pub fn init_window<E>(&mut self, make: impl FnOnce(&N) -> Result<W, E>) -> Result<&W, E> {
        Ok(match &mut self.drawing {
            Some(drawing) => drawing,
            slot @ None => slot.insert(make(&self.native)?),
        })
    }
}

// Private to this module: a cloned WlSurface proxy alone does not own the role.
pub trait Native {
    fn surface(&self) -> &WlSurface;
}

impl Native for LayerSurface {
    fn surface(&self) -> &WlSurface {
        self.wl_surface()
    }
}

/// The lock opens the GPU before asking the compositor for a role on this surface.
pub struct LockNative {
    role: Option<SessionLockSurface>,
    surface: WlSurface,
}

impl Native for LockNative {
    fn surface(&self) -> &WlSurface {
        &self.surface
    }
}

impl Window<LockNative> {
    pub fn lock(surface: WlSurface) -> Self {
        Self::new(LockNative {
            role: None,
            surface,
        })
    }

    pub fn attach_role(&mut self, make: impl FnOnce(WlSurface) -> SessionLockSurface) {
        if self.native.role.is_none() {
            self.native.role = Some(make(self.native.surface.clone()));
        }
    }
}

impl<N: Native> Window<N> {
    pub fn surface(&self) -> &WlSurface {
        self.native.surface()
    }

    pub fn drawing(&self) -> Option<&wgpu::Surface<'static>> {
        self.drawing.as_ref().map(|drawing| &drawing.surface)
    }

    fn draw_on(native: &N, instance: &wgpu::Instance) -> Result<Drawing, String> {
        let surface = native.surface();
        let display = surface.backend().upgrade().ok_or("the display is gone")?;
        let handle = display
            .display_handle()
            .map_err(|error| error.to_string())?;
        let ptr = NonNull::new(surface.id().as_ptr().cast()).ok_or("the surface is gone")?;
        // Both handles come from this proxy. Window stores the drawing before its owner,
        // exposes only a borrow and never replaces the role while the drawing is live.
        #[expect(unsafe_code)]
        let surface = unsafe {
            instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
                raw_display_handle: Some(handle.as_raw()),
                raw_window_handle: RawWindowHandle::Wayland(WaylandWindowHandle::new(ptr)),
            })
        }
        .map_err(|error| format!("cannot draw on the surface: {error}"))?;
        Ok(Drawing {
            surface,
            _display: display,
        })
    }

    pub fn start_gpu(
        &mut self,
        conn: &Connection,
        size: [f32; 2],
    ) -> Result<(Gpu, &wgpu::Surface<'static>), String> {
        if conn.backend().display_ptr().is_null() {
            return Err("no Wayland display to draw on".to_owned());
        }
        let mut descriptor =
            wgpu::InstanceDescriptor::new_with_display_handle(Box::new(conn.backend()));
        descriptor.backends = wgpu::Backends::VULKAN;
        let instance = wgpu::Instance::new(descriptor);
        let first = Self::draw_on(&self.native, &instance)?;
        let gpu = Gpu::open(instance, &first.surface, size)?;
        Ok((gpu, &self.drawing.insert(first).surface))
    }

    pub fn bind(&mut self, gpu: &Gpu) -> Result<&wgpu::Surface<'static>, String> {
        let drawing = self.init_window(|native| {
            let drawing = Self::draw_on(native, &gpu.instance)?;
            if !gpu.adapter.is_surface_supported(&drawing.surface) {
                return Err("the graphics adapter cannot draw on this surface".to_owned());
            }
            Ok(drawing)
        })?;
        Ok(&drawing.surface)
    }
}
