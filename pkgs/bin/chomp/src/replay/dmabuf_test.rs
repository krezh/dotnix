use super::{pixel_matches_drm_fourcc, validate_dmabuf, validate_drm_mapping};
use drm::buffer::DrmFourcc;
use ffmpeg_next::format::Pixel;
use ffmpeg_sys_next::{
    AVDRMFrameDescriptor, AVDRMLayerDescriptor, AVDRMObjectDescriptor, AVDRMPlaneDescriptor,
    AVPixelFormat,
};

#[test]
fn pixel_matches_drm_fourcc_accepts_only_matching_pairs() {
    let xrgb = DrmFourcc::Xrgb8888 as u32;
    let argb = DrmFourcc::Argb8888 as u32;
    assert!(pixel_matches_drm_fourcc(Pixel::BGRZ, xrgb));
    assert!(pixel_matches_drm_fourcc(Pixel::BGRA, argb));
    assert!(!pixel_matches_drm_fourcc(Pixel::BGRZ, argb));
    assert!(!pixel_matches_drm_fourcc(Pixel::BGRA, xrgb));
    assert!(!pixel_matches_drm_fourcc(
        Pixel::NV12,
        DrmFourcc::Nv12 as u32
    ));
    assert!(!pixel_matches_drm_fourcc(Pixel::BGRA, 0));
}

fn descriptor() -> AVDRMFrameDescriptor {
    // These are numeric layout fixtures, never converted into BorrowedFd.
    let mut desc = AVDRMFrameDescriptor {
        nb_objects: 1,
        objects: [AVDRMObjectDescriptor {
            fd: -1,
            size: 0,
            format_modifier: 0,
        }; 4],
        nb_layers: 1,
        layers: [AVDRMLayerDescriptor {
            format: DrmFourcc::Xrgb8888 as u32,
            nb_planes: 1,
            planes: [AVDRMPlaneDescriptor {
                object_index: 0,
                offset: 64,
                pitch: 7680,
            }; 4],
        }; 4],
    };
    desc.objects[0].fd = 7;
    desc.objects[0].format_modifier = 0x0102_0304_0506_0708;
    desc
}

#[test]
fn drm_mapping_requires_prime_and_an_aligned_descriptor() {
    let format = AVPixelFormat::AV_PIX_FMT_DRM_PRIME as i32;
    let desc = descriptor();
    let data = (&raw const desc).cast::<u8>();
    assert!(validate_drm_mapping(format, data).is_ok());
    assert!(validate_drm_mapping(format, std::ptr::null()).is_err());
    assert!(validate_drm_mapping(format, data.wrapping_add(1)).is_err());
    assert!(validate_drm_mapping(AVPixelFormat::AV_PIX_FMT_VAAPI as i32, data).is_err());
}

#[test]
fn planes_follow_object_indices_but_fences_are_per_distinct_fd() {
    let mut desc = descriptor();
    desc.nb_objects = 4;
    desc.objects[1].fd = 9;
    desc.objects[1].format_modifier = 0x99;
    desc.objects[2] = desc.objects[0];
    desc.objects[3].fd = 11;
    desc.layers[0].nb_planes = 4;
    desc.layers[0].planes[0].object_index = 1;
    desc.layers[0].planes[2].object_index = 1;
    desc.layers[0].planes[3].object_index = 2;
    let layout = validate_dmabuf(&desc, 1920, 1080, Pixel::BGRZ).unwrap();
    assert_eq!((layout.width, layout.height), (1920, 1080));
    assert_eq!(layout.planes.len(), 4);
    assert!(
        layout
            .planes
            .iter()
            .map(|p| layout.objects[p.object_index])
            .eq([9, 7, 9, 7])
    );
    assert!(
        layout
            .distinct_indices()
            .map(|i| layout.objects[i])
            .eq([7, 9, 11])
    );
    assert_eq!(layout.planes[0].offset, 64);
    assert_eq!(layout.planes[0].pitch, 7680);
    assert_eq!(layout.planes[0].modifier, 0x99);
    assert_eq!(layout.planes[1].modifier, 0x0102_0304_0506_0708);
    assert!(!layout.uniform_modifier());
    desc.objects[1].format_modifier = desc.objects[0].format_modifier;
    assert!(
        validate_dmabuf(&desc, 1920, 1080, Pixel::BGRZ)
            .unwrap()
            .uniform_modifier()
    );
}

#[test]
fn invalid_dimensions_and_formats_never_reach_wayland() {
    let mut desc = descriptor();
    let large = i32::MAX as u32 + 1;
    for (width, height) in [(0, 1080), (1920, 0), (large, 1080), (1920, large)] {
        assert!(validate_dmabuf(&desc, width, height, Pixel::BGRZ).is_err());
    }
    assert!(validate_dmabuf(&desc, 1920, 1080, Pixel::BGRA).is_err());
    assert!(validate_dmabuf(&desc, 1920, 1080, Pixel::None).is_err());
    desc.layers[0].format = 0;
    assert!(validate_dmabuf(&desc, 1920, 1080, Pixel::BGRZ).is_err());
}

#[test]
fn invalid_counts_indices_and_descriptors_are_rejected() {
    let rejected =
        |desc: &AVDRMFrameDescriptor| validate_dmabuf(desc, 1920, 1080, Pixel::BGRZ).is_err();
    for count in [-1, 0, 5] {
        let mut desc = descriptor();
        desc.nb_objects = count;
        assert!(rejected(&desc));
        let mut desc = descriptor();
        desc.layers[0].nb_planes = count;
        assert!(rejected(&desc));
    }
    for count in [0, 2] {
        let mut desc = descriptor();
        desc.nb_layers = count;
        assert!(rejected(&desc));
    }
    for index in [-1, 1] {
        let mut desc = descriptor();
        desc.layers[0].planes[0].object_index = index;
        assert!(rejected(&desc));
    }
    let mut desc = descriptor();
    desc.objects[0].fd = -1;
    assert!(rejected(&desc));
    desc.objects[0].fd = 0;
    assert!(!rejected(&desc));
    desc.nb_objects = 2;
    assert!(rejected(&desc));
}

#[test]
fn plane_offset_and_pitch_must_fit_the_protocol() {
    let large = u32::MAX as isize + 1;
    for (offset, pitch) in [(-1, 10), (large, 10), (0, 0), (0, -4), (0, large)] {
        let mut desc = descriptor();
        desc.layers[0].planes[0].offset = offset;
        desc.layers[0].planes[0].pitch = pitch;
        assert!(validate_dmabuf(&desc, 1920, 1080, Pixel::BGRZ).is_err());
    }
}
