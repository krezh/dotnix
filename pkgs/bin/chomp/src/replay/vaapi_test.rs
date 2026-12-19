use super::{FFMPEG, alloc_zeroed_video_frame};
use ffmpeg_next::{format::Pixel, frame};

pub(crate) fn assert_writable(output: &frame::Video) {
    // FFmpeg's read-only refcount query takes a non-const AVFrame pointer.
    #[expect(unsafe_code)]
    let writable = unsafe { ffmpeg_sys_next::av_frame_is_writable(output.as_ptr().cast_mut()) };
    assert!(writable > 0);
}

#[test]
fn alloc_zeroed_video_frame_initializes_full_planes_including_padding() {
    (*FFMPEG).unwrap();
    let mut bgra = alloc_zeroed_video_frame(Pixel::BGRA, 13, 7).unwrap();
    assert!(bgra.stride(0) > 13 * 4);
    assert!(bgra.data_mut(0).iter().all(|&byte| byte == 0));

    for (width, height) in [(18, 8), (17, 7)] {
        let nv12 = alloc_zeroed_video_frame(Pixel::NV12, width, height).unwrap();
        assert_eq!(nv12.planes(), 2);
        assert_eq!(nv12.data(1).len(), nv12.stride(1) * 4);
        assert!(nv12.data(0).iter().all(|&byte| byte == 0));
        assert!(nv12.data(1).iter().all(|&byte| byte == 0));
    }

    assert!(alloc_zeroed_video_frame(Pixel::BGRA, 0, 8).is_err());
    assert!(alloc_zeroed_video_frame(Pixel::BGRA, 8, 0).is_err());
}
