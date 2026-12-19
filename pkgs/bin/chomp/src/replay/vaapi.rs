use anyhow::{Context, Result};
use ffmpeg_next::{self as ffmpeg, Codec, Rational, codec, encoder, filter, format::Pixel, frame};
use ffmpeg_sys_next::{
    AVBufferRef, AVHWDeviceType, AVHWFramesContext, AVPixelFormat, av_buffer_replace,
    av_buffer_unref, av_buffersrc_parameters_alloc, av_buffersrc_parameters_set,
    av_frame_get_buffer, av_free, av_hwdevice_ctx_create, av_hwframe_ctx_alloc,
    av_hwframe_ctx_init, av_hwframe_get_buffer, av_hwframe_transfer_data,
    avfilter_graph_alloc_filter, avfilter_init_dict,
};
use std::ffi::CString;
use std::path::Path;
use std::ptr::{NonNull, null_mut};
use std::sync::LazyLock;

// Recreating an encoder must not rewrite ffmpeg-next's global error strings during a replay save.
pub(super) static FFMPEG: LazyLock<Result<(), ffmpeg::Error>> = LazyLock::new(ffmpeg::init);

pub(super) fn frame_dimensions(width: u32, height: u32) -> Result<(i32, i32)> {
    anyhow::ensure!(
        width > 0 && height > 0,
        "Video frame dimensions must be positive ({width}x{height})"
    );
    Ok((
        i32::try_from(width).context("Video frame width exceeds i32")?,
        i32::try_from(height).context("Video frame height exceeds i32")?,
    ))
}

pub(super) fn empty_video_frame() -> Result<frame::Video> {
    let frame = frame::Video::empty();
    #[expect(unsafe_code)]
    let ptr = unsafe { frame.as_ptr() };
    anyhow::ensure!(!ptr.is_null(), "Failed to allocate FFmpeg video frame");
    Ok(frame)
}

pub(super) fn alloc_zeroed_video_frame(
    format: Pixel,
    width: u32,
    height: u32,
) -> Result<frame::Video> {
    frame_dimensions(width, height)?;
    let mut frame = empty_video_frame()?;
    frame.set_format(format);
    frame.set_width(width);
    frame.set_height(height);
    // Video buffers are contiguous entries in AVFrame.buf, not necessarily one per plane.
    // Initialize the fresh allocations, including padding, before forming any Rust slices.
    #[expect(unsafe_code)]
    unsafe {
        let ptr = frame.as_mut_ptr();
        let result = av_frame_get_buffer(ptr, 32);
        anyhow::ensure!(
            result == 0,
            "Failed to allocate FFmpeg frame buffer: {}",
            ffmpeg::Error::from(result)
        );
        let buffers = &(*ptr).buf;
        anyhow::ensure!(!buffers[0].is_null(), "FFmpeg allocated no video buffer");
        for &buffer in buffers {
            let Some(buffer) = buffer.as_ref() else { break };
            let data = NonNull::new(buffer.data).context("FFmpeg omitted video buffer data")?;
            std::ptr::write_bytes(data.as_ptr(), 0, buffer.size);
        }
    }
    Ok(frame)
}

/// One owned FFmpeg reference, including while its context is being initialized.
struct BufferRef(NonNull<AVBufferRef>);

impl BufferRef {
    fn as_ptr(&self) -> *mut AVBufferRef {
        self.0.as_ptr()
    }
}

impl Drop for BufferRef {
    fn drop(&mut self) {
        let mut reference = self.as_ptr();
        #[expect(unsafe_code)]
        unsafe {
            av_buffer_unref(&mut reference)
        };
    }
}

pub(super) struct HardwareDevice(BufferRef);

impl HardwareDevice {
    pub(super) fn open(path: &Path) -> Result<Self> {
        let path = CString::new(path.as_os_str().as_encoded_bytes())?;
        let mut pointer = null_mut();
        #[expect(unsafe_code)]
        let result = unsafe {
            av_hwdevice_ctx_create(
                &mut pointer,
                AVHWDeviceType::AV_HWDEVICE_TYPE_VAAPI,
                path.as_ptr(),
                null_mut(),
                0,
            )
        };
        anyhow::ensure!(
            result == 0,
            "Failed to open VA-API device: {}",
            ffmpeg::Error::from(result)
        );
        Ok(Self(BufferRef(
            NonNull::new(pointer).context("Missing VA-API device context")?,
        )))
    }

    pub(super) fn frames(
        &self,
        format: Pixel,
        (width, height): (i32, i32),
    ) -> Result<HardwareFrames> {
        // Each pool retains its own reference to the device.
        #[expect(unsafe_code)]
        let pointer = unsafe { av_hwframe_ctx_alloc(self.0.as_ptr()) };
        let buffer =
            BufferRef(NonNull::new(pointer).context("Failed to allocate VA-API frame context")?);
        // Only the fresh, unpublished context may be configured before init.
        #[expect(unsafe_code)]
        let result = unsafe {
            let data = (*pointer).data.cast::<AVHWFramesContext>();
            anyhow::ensure!(
                !data.is_null() && data.is_aligned(),
                "Missing or misaligned VA-API frame context"
            );
            let context = &mut *data;
            context.format = AVPixelFormat::AV_PIX_FMT_VAAPI;
            context.sw_format = format.into();
            context.width = width;
            context.height = height;
            context.initial_pool_size = 5;
            av_hwframe_ctx_init(pointer)
        };
        anyhow::ensure!(
            result == 0,
            "Failed to initialize VA-API frames: {}",
            ffmpeg::Error::from(result)
        );
        Ok(HardwareFrames {
            buffer,
            format,
            width,
            height,
        })
    }
}

pub(super) struct HardwareFrames {
    buffer: BufferRef,
    format: Pixel,
    width: i32,
    height: i32,
}

impl HardwareFrames {
    pub(super) fn dimensions(&self) -> (u32, u32) {
        (self.width as u32, self.height as u32)
    }

    pub(super) fn format(&self) -> Pixel {
        self.format
    }

    pub(super) fn allocate(&self) -> Result<frame::Video> {
        let mut frame = empty_video_frame()?;
        #[expect(unsafe_code)]
        let result = unsafe { av_hwframe_get_buffer(self.buffer.as_ptr(), frame.as_mut_ptr(), 0) };
        anyhow::ensure!(
            result == 0,
            "Failed to allocate VA-API frame: {}",
            ffmpeg::Error::from(result)
        );
        Ok(frame)
    }

    pub(super) fn upload(&self, source: &frame::Video) -> Result<frame::Video> {
        let mut hardware = self.allocate()?;
        #[expect(unsafe_code)]
        let result = unsafe { av_hwframe_transfer_data(hardware.as_mut_ptr(), source.as_ptr(), 0) };
        anyhow::ensure!(
            result == 0,
            "Failed to upload captured pixels: {}",
            ffmpeg::Error::from(result)
        );
        Ok(hardware)
    }

    pub(super) fn encoder(&self, codec: Codec) -> Result<encoder::video::Video> {
        let mut context = codec::Context::new_with_codec(codec);
        // Check the allocation before ffmpeg-next dereferences it. The codec retains its own pool reference.
        #[expect(unsafe_code)]
        let result = unsafe {
            let ptr = context.as_mut_ptr();
            anyhow::ensure!(!ptr.is_null(), "Failed to allocate FFmpeg codec context");
            av_buffer_replace(&raw mut (*ptr).hw_frames_ctx, self.buffer.as_ptr())
        };
        anyhow::ensure!(
            result == 0,
            "Failed to reference VA-API frame context: {}",
            ffmpeg::Error::from(result)
        );
        let mut video = context
            .encoder()
            .video()
            .context("Failed to create VA-API encoder")?;
        video.set_width(self.width as u32);
        video.set_height(self.height as u32);
        video.set_format(Pixel::VAAPI);
        Ok(video)
    }

    pub(super) fn source_graph(&self, time_base: Rational) -> Result<filter::Graph> {
        let mut graph = filter::Graph::new();
        let filter = filter::find("buffer").context("FFmpeg buffer filter unavailable")?;
        // The graph owns the source. parameters_set takes a separate reference to the pool.
        #[expect(unsafe_code)]
        unsafe {
            let source =
                avfilter_graph_alloc_filter(graph.as_mut_ptr(), filter.as_ptr(), c"in".as_ptr());
            anyhow::ensure!(!source.is_null(), "Failed to allocate VA-API filter source");
            let parameters = av_buffersrc_parameters_alloc();
            anyhow::ensure!(
                !parameters.is_null(),
                "Failed to allocate filter parameters"
            );
            (*parameters).width = self.width;
            (*parameters).height = self.height;
            (*parameters).format = AVPixelFormat::AV_PIX_FMT_VAAPI as i32;
            (*parameters).time_base = time_base.into();
            (*parameters).hw_frames_ctx = self.buffer.as_ptr();
            let result = av_buffersrc_parameters_set(source, parameters);
            av_free(parameters.cast());
            anyhow::ensure!(result == 0, "Failed to configure VA-API filter source");
            let result = avfilter_init_dict(source, null_mut());
            anyhow::ensure!(result == 0, "Failed to initialize VA-API filter source");
        }
        Ok(graph)
    }
}

#[cfg(test)]
#[path = "vaapi_test.rs"]
pub(super) mod tests;
