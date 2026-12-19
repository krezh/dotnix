//! Makes the images [`share`](crate::share) hands out, each a wgpu texture the frontend samples:
//! uploaded from pixels, or Vulkan images on island's own device, laid out in a DRM modifier the
//! compositor takes and exported to it as dma-buf.

use std::{
    os::fd::{FromRawFd, OwnedFd},
    sync::{Arc, Mutex},
    time::Duration,
};

use ash::{ext, khr, vk};
use tracing::warn;
use wgpu::hal::{api::Vulkan, vulkan::TextureMemory};

use super::renderer::DeviceQueue;
use crate::{
    share::{self, ARGB8888, Access, Exported, Image, LeaseGuard, Shared, XRGB8888},
    sync::lock,
};

/// Blue first in memory, as both DRM formats it takes are.
const FORMAT: vk::Format = vk::Format::B8G8R8A8_UNORM;
const HANDLE: vk::ExternalMemoryHandleTypeFlags = vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT;
const ACQUIRE_TIMEOUT: Duration = Duration::from_millis(1000);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ModifierSupport {
    modifier: u64,
    max_extent: vk::Extent3D,
    max_resource_size: vk::DeviceSize,
}

fn upload_layout((width, height): (u32, u32)) -> Option<(u32, usize)> {
    if width == 0 || height == 0 {
        return None;
    }
    let bytes_per_row = width.checked_mul(4)?;
    let total = bytes_per_row
        .checked_mul(height)
        .and_then(|bytes| usize::try_from(bytes).ok())?;
    Some((bytes_per_row, total))
}

fn validate_export_size((width, height): (u32, u32), max_texture_dim: u32) -> Result<(), String> {
    if width == 0 || height == 0 {
        return Err("image extent must be non-zero".to_owned());
    }
    if i32::try_from(width).is_err() || i32::try_from(height).is_err() {
        return Err("image extent does not fit Wayland".to_owned());
    }
    if width > max_texture_dim || height > max_texture_dim {
        return Err("image extent exceeds device texture limit".to_owned());
    }
    Ok(())
}

fn check_modifier_properties(
    modifier: u64,
    image_props: &vk::ImageFormatProperties,
    external_props: &vk::ExternalMemoryProperties,
) -> Option<ModifierSupport> {
    if !external_props.compatible_handle_types.contains(HANDLE) {
        return None;
    }
    if !external_props
        .external_memory_features
        .contains(vk::ExternalMemoryFeatureFlags::EXPORTABLE)
    {
        return None;
    }
    if image_props.max_extent.width == 0
        || image_props.max_extent.height == 0
        || image_props.max_extent.depth == 0
        || image_props.max_mip_levels == 0
        || image_props.max_array_layers == 0
        || !image_props
            .sample_counts
            .contains(vk::SampleCountFlags::TYPE_1)
    {
        return None;
    }
    Some(ModifierSupport {
        modifier,
        max_extent: image_props.max_extent,
        max_resource_size: image_props.max_resource_size,
    })
}

fn filter_modifiers(
    supported: &[ModifierSupport],
    offered: &[u64],
    (width, height): (u32, u32),
) -> Vec<u64> {
    supported
        .iter()
        .filter(|layout| {
            offered.contains(&layout.modifier)
                && width <= layout.max_extent.width
                && height <= layout.max_extent.height
                && 1 <= layout.max_extent.depth
        })
        .map(|layout| layout.modifier)
        .collect()
}

fn convert_plane_layout(
    row_pitch: vk::DeviceSize,
    offset: vk::DeviceSize,
    alloc_size: vk::DeviceSize,
    max_resource_size: vk::DeviceSize,
) -> Result<(u32, u32), String> {
    if alloc_size == 0 || (max_resource_size > 0 && alloc_size > max_resource_size) {
        return Err("image memory size exceeds modifier limit".to_owned());
    }
    if offset >= alloc_size {
        return Err("image plane offset exceeds allocation".to_owned());
    }
    let stride = u32::try_from(row_pitch)
        .ok()
        .filter(|&stride| stride > 0)
        .ok_or_else(|| "image stride does not fit Wayland".to_owned())?;
    let offset =
        u32::try_from(offset).map_err(|_| "image offset does not fit Wayland".to_owned())?;
    Ok((stride, offset))
}

/// Owns the Vulkan image from creation, including before memory is bound.
/// Only a fully exported allocation is shared with the compositor and GPU callbacks.
struct RawAllocation {
    device: wgpu::Device,
    device_id: u64,
    image: vk::Image,
    memory: vk::DeviceMemory,
    size: wgpu::Extent3d,
}

impl RawAllocation {
    fn wrap_sampled(&self, drop_callback: wgpu::hal::DropCallback) -> Option<wgpu::Texture> {
        // Borrow the device that allocated this image. The callback holds the image and
        // its dedicated memory until HAL has finished with the sampled texture.
        #[expect(unsafe_code)]
        let hal = unsafe { self.device.as_hal::<Vulkan>() }?;
        #[expect(unsafe_code)]
        let hal_texture = unsafe {
            hal.texture_from_raw(
                self.image,
                &wgpu::hal::TextureDescriptor {
                    label: Some("window"),
                    size: self.size,
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Bgra8Unorm,
                    usage: wgpu::wgt::TextureUses::RESOURCE,
                    memory_flags: wgpu::hal::MemoryFlags::empty(),
                    view_formats: Vec::new(),
                    texture_binding_view_dimension: None,
                },
                Some(drop_callback),
                TextureMemory::External,
            )
        };
        drop(hal);
        // The compositor's write fence and the acquire submission have both completed.
        // Match the HAL descriptor and the actual shader-read layout, without clearing it.
        #[expect(unsafe_code)]
        let texture = unsafe {
            self.device.create_texture_from_hal::<Vulkan>(
                hal_texture,
                &wgpu::TextureDescriptor {
                    label: Some("window"),
                    size: self.size,
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Bgra8Unorm,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                    texture_binding_view_dimension: None,
                },
                wgpu::wgt::TextureUses::RESOURCE,
                true,
            )
        };
        Some(texture)
    }
}

impl Drop for RawAllocation {
    fn drop(&mut self) {
        // Only our image and memory are destroyed, never wgpu's device. In-flight
        // submissions retain an Arc, so no queue can still be using the allocation.
        #[expect(unsafe_code)]
        let hal = unsafe { self.device.as_hal::<Vulkan>() };
        if let Some(hal) = hal {
            let raw = hal.raw_device();
            #[expect(unsafe_code)]
            unsafe {
                raw.destroy_image(self.image, None);
                if self.memory != vk::DeviceMemory::null() {
                    raw.free_memory(self.memory, None);
                }
            }
        }
    }
}

struct PendingRelease {
    alloc: Arc<RawAllocation>,
    lease: LeaseGuard,
}

pub(super) struct DeviceTexture {
    texture: wgpu::Texture,
    device_id: u64,
}

impl DeviceTexture {
    pub(super) fn same_device(&self, device_id: u64) -> bool {
        self.device_id == device_id
    }

    pub(super) fn texture(&self) -> &wgpu::Texture {
        &self.texture
    }
}

struct ExportedBacking {
    queue: wgpu::Queue,
    alloc: Arc<RawAllocation>,
    pending_releases: Arc<Mutex<Vec<PendingRelease>>>,
}

fn acquire_sync(raw: &ExportedBacking, lease: Option<&LeaseGuard>) -> Result<(), String> {
    let acquire = raw
        .alloc
        .record_transfer(Transfer::Acquire)
        .ok_or("cannot record dma-buf acquire barrier")?;
    let Some(index) = raw.queue.submit([acquire]) else {
        if let Some(lease) = lease {
            lease.poison();
        }
        return Err("dma-buf acquire submission failed".to_owned());
    };
    let keep_alloc = Arc::clone(&raw.alloc);
    let keep_lease = lease.cloned();
    raw.queue.on_submitted_work_done(move || {
        drop(keep_alloc);
        drop(keep_lease);
    });
    match raw.alloc.device.poll(wgpu::PollType::Wait {
        submission_index: Some(index),
        timeout: Some(ACQUIRE_TIMEOUT),
    }) {
        Ok(status) if status.wait_finished() => Ok(()),
        Ok(_) => {
            if let Some(lease) = lease {
                lease.poison();
            }
            Err("dma-buf acquire did not finish".to_owned())
        }
        Err(error) => {
            if let Some(lease) = lease {
                lease.poison();
            }
            Err(format!("dma-buf acquire failed: {error}"))
        }
    }
}

impl Exported for ExportedBacking {
    fn import(&self, access: Access) -> Result<Image, String> {
        let lease = access.into_lease();
        acquire_sync(self, lease.as_ref())?;
        let alloc = Arc::clone(&self.alloc);
        let release: wgpu::hal::DropCallback = match &lease {
            None => Box::new(move || drop(alloc)),
            Some(lease) => {
                let pending_releases = Arc::clone(&self.pending_releases);
                let lease = lease.clone();
                Box::new(move || {
                    let waker = lease.waker();
                    lock(&pending_releases).push(PendingRelease { alloc, lease });
                    if let Some(waker) = waker {
                        waker.wake();
                    }
                })
            }
        };
        let Some(texture) = self.alloc.wrap_sampled(release) else {
            if let Some(lease) = lease {
                lease.poison();
            }
            return Err("cannot wrap imported dma-buf texture".to_owned());
        };
        Ok(Arc::new(DeviceTexture {
            texture,
            device_id: self.alloc.device_id,
        }))
    }
}

#[derive(Clone, Copy)]
enum Transfer {
    Acquire,
    Release,
}

impl Transfer {
    fn barrier(self, image: vk::Image, family: u32) -> vk::ImageMemoryBarrier<'static> {
        let barrier = vk::ImageMemoryBarrier::default()
            .image(image)
            .subresource_range(vk::ImageSubresourceRange {
                aspect_mask: vk::ImageAspectFlags::COLOR,
                base_mip_level: 0,
                level_count: 1,
                base_array_layer: 0,
                layer_count: 1,
            });
        match self {
            Self::Acquire => barrier
                .dst_access_mask(vk::AccessFlags::SHADER_READ)
                .old_layout(vk::ImageLayout::GENERAL)
                .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                .src_queue_family_index(vk::QUEUE_FAMILY_FOREIGN_EXT)
                .dst_queue_family_index(family),
            Self::Release => barrier
                .src_access_mask(vk::AccessFlags::SHADER_READ)
                .old_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                .new_layout(vk::ImageLayout::GENERAL)
                .src_queue_family_index(family)
                .dst_queue_family_index(vk::QUEUE_FAMILY_FOREIGN_EXT),
        }
    }
}

impl RawAllocation {
    fn record_transfer(&self, transfer: Transfer) -> Option<wgpu::CommandBuffer> {
        use vk::PipelineStageFlags as Stage;
        let (label, src, dst) = match transfer {
            Transfer::Acquire => ("dmabuf-acquire", Stage::TOP_OF_PIPE, Stage::ALL_GRAPHICS),
            Transfer::Release => ("dmabuf-release", Stage::ALL_GRAPHICS, Stage::BOTTOM_OF_PIPE),
        };
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some(label) });
        // Image, queue family and encoder belong to this same device.
        #[expect(unsafe_code)]
        let hal = unsafe { self.device.as_hal::<Vulkan>() }?;
        let barrier = transfer.barrier(self.image, hal.queue_family_index());
        // Only record into wgpu's open command buffer. wgpu retains ownership and ends it.
        #[expect(unsafe_code)]
        unsafe {
            encoder.as_hal_mut::<Vulkan, _, _>(|encoder| {
                let cmd = encoder?.raw_handle();
                hal.raw_device().cmd_pipeline_barrier(
                    cmd,
                    src,
                    dst,
                    vk::DependencyFlags::empty(),
                    &[],
                    &[],
                    &[barrier],
                );
                Some(())
            })
        }?;
        drop(hal);
        Some(encoder.finish())
    }
}

pub struct Images {
    paired: DeviceQueue,
    device_id: u64,
    exporter: Option<Exporter>,
    pending_releases: Arc<Mutex<Vec<PendingRelease>>>,
}

impl Images {
    pub(super) fn offer(paired: &DeviceQueue) -> u64 {
        let device_id = share::next_device_id();
        let pending_releases = Arc::new(Mutex::new(Vec::new()));
        let exporter = Exporter::new(paired, device_id, Arc::clone(&pending_releases));
        share::offer(
            device_id,
            Box::new(Self {
                paired: paired.clone(),
                device_id,
                exporter,
                pending_releases,
            }),
        );
        device_id
    }
}

impl share::Maker for Images {
    fn make(&self, size: (u32, u32), fourcc: u32, modifiers: &[u64]) -> Option<Shared> {
        if ![ARGB8888, XRGB8888].contains(&fourcc) {
            return None;
        }
        match self.exporter.as_ref()?.export(size, modifiers) {
            Ok(shared) => Some(shared),
            Err(error) => {
                warn!("cannot share an image with the compositor: {error}");
                None
            }
        }
    }

    fn upload(&self, (width, height): (u32, u32), pixels: &[u8]) -> Option<Image> {
        let (bytes_per_row, total) = upload_layout((width, height))?;
        if pixels.len() != total {
            return None;
        }
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let texture = self
            .paired
            .device()
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("picture"),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Bgra8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
        self.paired.queue().write_texture(
            texture.as_image_copy(),
            pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(bytes_per_row),
                rows_per_image: Some(height),
            },
            size,
        );
        Some(Arc::new(DeviceTexture {
            texture,
            device_id: self.device_id,
        }))
    }

    fn poll(&self) {
        let _ = self.paired.device().poll(wgpu::PollType::Poll);
        let releases = std::mem::take(&mut *lock(&self.pending_releases));
        let submitted = !releases.is_empty();
        for pending in releases {
            let Some(release) = pending.alloc.record_transfer(Transfer::Release) else {
                pending.lease.poison();
                continue;
            };
            if self.paired.queue().submit([release]).is_none() {
                pending.lease.poison();
                continue;
            }
            let alloc = pending.alloc;
            let lease = pending.lease;
            self.paired.queue().on_submitted_work_done(move || {
                drop(alloc);
                drop(lease);
            });
        }
        if submitted {
            let _ = self.paired.device().poll(wgpu::PollType::Poll);
        }
    }
}

struct Exporter {
    paired: DeviceQueue,
    device_id: u64,
    pending_releases: Arc<Mutex<Vec<PendingRelease>>>,
    layouts: Vec<ModifierSupport>,
    memory: vk::PhysicalDeviceMemoryProperties,
    fds: khr::external_memory_fd::Device,
    modifiers: ext::image_drm_format_modifier::Device,
}

impl Exporter {
    fn new(
        paired: &DeviceQueue,
        device_id: u64,
        pending_releases: Arc<Mutex<Vec<PendingRelease>>>,
    ) -> Option<Self> {
        // The retained device owns the Vulkan handles behind both extension tables.
        #[expect(unsafe_code)]
        let hal = unsafe { paired.device().as_hal::<Vulkan>() }?;
        let enabled = hal.enabled_device_extensions();
        if ![
            khr::external_memory_fd::NAME,
            ext::external_memory_dma_buf::NAME,
            ext::image_drm_format_modifier::NAME,
            ext::queue_family_foreign::NAME,
        ]
        .iter()
        .all(|name| enabled.contains(name))
        {
            return None;
        }
        let raw = hal.raw_device();
        let instance = hal.shared_instance().raw_instance();
        let physical = hal.raw_physical_device();
        // Query the count, then give the same physical device exactly that many slots.
        let mut list = vk::DrmFormatModifierPropertiesListEXT::default();
        let mut properties = vk::FormatProperties2::default().push_next(&mut list);
        #[expect(unsafe_code)]
        unsafe {
            instance.get_physical_device_format_properties2(physical, FORMAT, &mut properties)
        };
        let count = list.drm_format_modifier_count as usize;
        let mut known = vec![vk::DrmFormatModifierPropertiesEXT::default(); count];
        let mut list = vk::DrmFormatModifierPropertiesListEXT::default()
            .drm_format_modifier_properties(&mut known);
        let mut properties = vk::FormatProperties2::default().push_next(&mut list);
        #[expect(unsafe_code)]
        unsafe {
            instance.get_physical_device_format_properties2(physical, FORMAT, &mut properties)
        };
        let sampled = vk::FormatFeatureFlags::SAMPLED_IMAGE
            | vk::FormatFeatureFlags::SAMPLED_IMAGE_FILTER_LINEAR;
        let layouts: Vec<ModifierSupport> = known
            .iter()
            .filter(|known| {
                known.drm_format_modifier_plane_count == 1
                    && known.drm_format_modifier_tiling_features.contains(sampled)
            })
            .filter_map(|known| {
                let modifier = known.drm_format_modifier;
                let mut external_info =
                    vk::PhysicalDeviceExternalImageFormatInfo::default().handle_type(HANDLE);
                let mut modifier_info = vk::PhysicalDeviceImageDrmFormatModifierInfoEXT::default()
                    .drm_format_modifier(modifier)
                    .sharing_mode(vk::SharingMode::EXCLUSIVE);
                let format_info = vk::PhysicalDeviceImageFormatInfo2::default()
                    .format(FORMAT)
                    .ty(vk::ImageType::TYPE_2D)
                    .tiling(vk::ImageTiling::DRM_FORMAT_MODIFIER_EXT)
                    .usage(vk::ImageUsageFlags::SAMPLED)
                    .flags(vk::ImageCreateFlags::empty())
                    .push_next(&mut external_info)
                    .push_next(&mut modifier_info);
                let mut external_props = vk::ExternalImageFormatProperties::default();
                let mut format_props =
                    vk::ImageFormatProperties2::default().push_next(&mut external_props);
                // The input and output pNext chains live through this synchronous query.
                #[expect(unsafe_code)]
                let ok = unsafe {
                    instance.get_physical_device_image_format_properties2(
                        physical,
                        &format_info,
                        &mut format_props,
                    )
                };
                if ok.is_err() {
                    return None;
                }
                check_modifier_properties(
                    modifier,
                    &format_props.image_format_properties,
                    &external_props.external_memory_properties,
                )
            })
            .collect();
        if layouts.is_empty() {
            return None;
        }
        // The physical device came from this instance and is still borrowed above.
        #[expect(unsafe_code)]
        let memory = unsafe { instance.get_physical_device_memory_properties(physical) };
        Some(Self {
            layouts,
            memory,
            fds: khr::external_memory_fd::Device::new(instance, raw),
            modifiers: ext::image_drm_format_modifier::Device::new(instance, raw),
            paired: paired.clone(),
            device_id,
            pending_releases,
        })
    }

    fn export(&self, (width, height): (u32, u32), modifiers: &[u64]) -> Result<Shared, String> {
        validate_export_size(
            (width, height),
            self.paired.device().limits().max_texture_dimension_2d,
        )?;
        let usable = filter_modifiers(&self.layouts, modifiers, (width, height));
        if usable.is_empty() {
            return Err("no layout both sides take".to_owned());
        }
        // Borrow the device whose extension tables and memory types were queried in new.
        #[expect(unsafe_code)]
        let hal =
            unsafe { self.paired.device().as_hal::<Vulkan>() }.ok_or("the device is not Vulkan")?;
        let device = hal.raw_device();

        let mut chosen =
            vk::ImageDrmFormatModifierListCreateInfoEXT::default().drm_format_modifiers(&usable);
        let mut external = vk::ExternalMemoryImageCreateInfo::default().handle_types(HANDLE);
        let info = vk::ImageCreateInfo::default()
            .image_type(vk::ImageType::TYPE_2D)
            .format(FORMAT)
            .extent(vk::Extent3D {
                width,
                height,
                depth: 1,
            })
            .mip_levels(1)
            .array_layers(1)
            .samples(vk::SampleCountFlags::TYPE_1)
            .tiling(vk::ImageTiling::DRM_FORMAT_MODIFIER_EXT)
            .usage(vk::ImageUsageFlags::SAMPLED)
            .sharing_mode(vk::SharingMode::EXCLUSIVE)
            .initial_layout(vk::ImageLayout::UNDEFINED)
            .push_next(&mut external)
            .push_next(&mut chosen);
        // The modifier list lives through creation and contains only supported extents.
        #[expect(unsafe_code)]
        let image = unsafe { device.create_image(&info, None) }
            .map_err(|error| format!("cannot make the image: {error}"))?;
        let mut alloc = RawAllocation {
            device: self.paired.device().clone(),
            device_id: self.device_id,
            image,
            memory: vk::DeviceMemory::null(),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        };

        // This live, single-plane image was created on the queried device.
        #[expect(unsafe_code)]
        let needs = unsafe { device.get_image_memory_requirements(image) };
        if needs.size == 0 {
            return Err("image reported empty memory requirements".to_owned());
        }
        let types = &self.memory;
        let fits = |index: u32| needs.memory_type_bits & (1 << index) != 0;
        let Some(index) = (0..types.memory_type_count)
            .find(|&index| {
                fits(index)
                    && types.memory_types[index as usize]
                        .property_flags
                        .contains(vk::MemoryPropertyFlags::DEVICE_LOCAL)
            })
            .or_else(|| (0..types.memory_type_count).find(|&index| fits(index)))
        else {
            return Err("no memory the image fits in".to_owned());
        };
        let mut exported = vk::ExportMemoryAllocateInfo::default().handle_types(HANDLE);
        let mut dedicated = vk::MemoryDedicatedAllocateInfo::default().image(image);
        let allocation = vk::MemoryAllocateInfo::default()
            .allocation_size(needs.size)
            .memory_type_index(index)
            .push_next(&mut exported)
            .push_next(&mut dedicated);
        // Dedicated memory uses the image's reported size and a compatible type at offset zero.
        #[expect(unsafe_code)]
        let memory = unsafe { device.allocate_memory(&allocation, None) }
            .map_err(|error| format!("cannot give the image memory: {error}"))?;
        alloc.memory = memory;
        #[expect(unsafe_code)]
        unsafe { device.bind_image_memory(image, alloc.memory, 0) }
            .map_err(|error| format!("cannot give the image memory: {error}"))?;

        // DRM tiling was requested with a list of single-plane modifiers.
        let mut laid = vk::ImageDrmFormatModifierPropertiesEXT::default();
        #[expect(unsafe_code)]
        unsafe {
            self.modifiers
                .get_image_drm_format_modifier_properties(image, &mut laid)
        }
        .map_err(|error| format!("cannot read the image's layout: {error}"))?;
        let chosen_layout = self
            .layouts
            .iter()
            .find(|layout| layout.modifier == laid.drm_format_modifier)
            .ok_or("driver selected an unsupported modifier")?;
        // The bound image has exactly one memory plane, mip level and array layer.
        #[expect(unsafe_code)]
        let plane = unsafe {
            device.get_image_subresource_layout(
                image,
                vk::ImageSubresource {
                    aspect_mask: vk::ImageAspectFlags::MEMORY_PLANE_0_EXT,
                    mip_level: 0,
                    array_layer: 0,
                },
            )
        };
        let (stride, offset) = convert_plane_layout(
            plane.row_pitch,
            plane.offset,
            needs.size,
            chosen_layout.max_resource_size,
        )?;
        let export = vk::MemoryGetFdInfoKHR::default()
            .memory(alloc.memory)
            .handle_type(HANDLE);
        // The dedicated allocation was made exportable with this exact handle type.
        #[expect(unsafe_code)]
        let raw_fd = unsafe { self.fds.get_memory_fd(&export) }
            .map_err(|error| format!("cannot export the image: {error}"))?;
        if raw_fd < 0 {
            return Err("cannot export the image: invalid descriptor".to_owned());
        }
        // vkGetMemoryFdKHR transfers a new descriptor to the caller.
        #[expect(unsafe_code)]
        let fd = unsafe { OwnedFd::from_raw_fd(raw_fd) };
        drop(hal);
        let backing = Box::new(ExportedBacking {
            queue: self.paired.queue().clone(),
            alloc: Arc::new(alloc),
            pending_releases: Arc::clone(&self.pending_releases),
        });
        Ok(Shared::new(
            fd,
            stride,
            offset,
            laid.drm_format_modifier,
            (width, height),
            self.device_id,
            backing,
        ))
    }
}

#[cfg(test)]
#[path = "export_test.rs"]
mod tests;
