#![forbid(unsafe_code)]

use ash::vk;

use super::{
    HANDLE, ModifierSupport, Transfer, check_modifier_properties, convert_plane_layout,
    filter_modifiers, upload_layout, validate_export_size,
};

#[test]
fn ownership_returns_to_the_compositor_in_general_layout() {
    let image = vk::Image::null();
    let acquire = Transfer::Acquire.barrier(image, 3);
    let release = Transfer::Release.barrier(image, 3);
    assert_eq!(acquire.src_queue_family_index, vk::QUEUE_FAMILY_FOREIGN_EXT);
    assert_eq!(acquire.dst_queue_family_index, 3);
    assert_eq!(release.src_queue_family_index, 3);
    assert_eq!(release.dst_queue_family_index, vk::QUEUE_FAMILY_FOREIGN_EXT);
    assert_eq!(acquire.old_layout, vk::ImageLayout::GENERAL);
    assert_eq!(
        acquire.new_layout,
        vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL
    );
    assert_eq!(release.old_layout, acquire.new_layout);
    assert_eq!(release.new_layout, acquire.old_layout);
    assert!(acquire.src_access_mask.is_empty());
    assert_eq!(acquire.dst_access_mask, vk::AccessFlags::SHADER_READ);
    assert_eq!(release.src_access_mask, vk::AccessFlags::SHADER_READ);
    assert!(release.dst_access_mask.is_empty());
}

#[test]
fn upload_layout_rejects_zero_and_overflow() {
    assert!(upload_layout((0, 10)).is_none());
    assert!(upload_layout((10, 0)).is_none());
    assert!(upload_layout((u32::MAX, 1)).is_none());
    assert!(upload_layout((65_536, 65_536)).is_none());
    assert_eq!(upload_layout((16, 8)), Some((64, 512)));
}

#[test]
fn validate_export_size_enforces_nonzero_wayland_and_device_bounds() {
    assert!(validate_export_size((0, 100), 8192).is_err());
    assert!(validate_export_size((100, 0), 8192).is_err());
    assert!(validate_export_size((i32::MAX as u32 + 1, 10), u32::MAX).is_err());
    assert!(validate_export_size((10, i32::MAX as u32 + 1), u32::MAX).is_err());
    assert!(validate_export_size((4097, 100), 4096).is_err());
    assert!(validate_export_size((1920, 1080), 4096).is_ok());
}

#[test]
fn check_modifier_properties_requires_exportable_dmabuf_and_valid_limits() {
    let valid_image = vk::ImageFormatProperties {
        max_extent: vk::Extent3D {
            width: 4096,
            height: 4096,
            depth: 1,
        },
        max_mip_levels: 1,
        max_array_layers: 1,
        sample_counts: vk::SampleCountFlags::TYPE_1,
        max_resource_size: 1 << 30,
    };
    let valid_external = vk::ExternalMemoryProperties {
        external_memory_features: vk::ExternalMemoryFeatureFlags::EXPORTABLE,
        export_from_imported_handle_types: HANDLE,
        compatible_handle_types: HANDLE,
    };
    assert_eq!(
        check_modifier_properties(42, &valid_image, &valid_external),
        Some(ModifierSupport {
            modifier: 42,
            max_extent: valid_image.max_extent,
            max_resource_size: valid_image.max_resource_size,
        })
    );

    let not_exportable = vk::ExternalMemoryProperties {
        external_memory_features: vk::ExternalMemoryFeatureFlags::IMPORTABLE,
        ..valid_external
    };
    assert!(check_modifier_properties(42, &valid_image, &not_exportable).is_none());

    let wrong_handle = vk::ExternalMemoryProperties {
        compatible_handle_types: vk::ExternalMemoryHandleTypeFlags::OPAQUE_FD,
        ..valid_external
    };
    assert!(check_modifier_properties(42, &valid_image, &wrong_handle).is_none());

    let no_samples = vk::ImageFormatProperties {
        sample_counts: vk::SampleCountFlags::empty(),
        ..valid_image
    };
    assert!(check_modifier_properties(42, &no_samples, &valid_external).is_none());
}

#[test]
fn filter_modifiers_checks_both_modifier_match_and_extent_limits() {
    let supported = [
        ModifierSupport {
            modifier: 1,
            max_extent: vk::Extent3D {
                width: 1920,
                height: 1080,
                depth: 1,
            },
            max_resource_size: 1 << 30,
        },
        ModifierSupport {
            modifier: 2,
            max_extent: vk::Extent3D {
                width: 4096,
                height: 4096,
                depth: 1,
            },
            max_resource_size: 1 << 30,
        },
    ];
    assert_eq!(
        filter_modifiers(&supported, &[1, 2], (1920, 1080)),
        vec![1, 2]
    );
    assert_eq!(filter_modifiers(&supported, &[1, 2], (2560, 1440)), vec![2]);
    assert!(filter_modifiers(&supported, &[1], (2560, 1440)).is_empty());
}

#[test]
fn convert_plane_layout_rejects_truncation_and_out_of_range_sizes() {
    assert!(convert_plane_layout(0, 0, 4096, 8192).is_err());
    assert!(convert_plane_layout(u64::from(u32::MAX) + 1, 0, 1 << 40, 0).is_err());
    assert!(convert_plane_layout(64, u64::from(u32::MAX) + 1, 1 << 40, 0).is_err());
    assert!(convert_plane_layout(64, 4096, 4096, 8192).is_err());
    assert!(convert_plane_layout(64, 0, 8193, 8192).is_err());
    assert_eq!(convert_plane_layout(256, 64, 4096, 8192), Ok((256, 64)));
}
