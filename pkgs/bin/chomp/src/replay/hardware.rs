use super::dmabuf::Dmabuf;
use super::fence;
use super::vaapi::{
    FFMPEG, HardwareDevice, HardwareFrames, alloc_zeroed_video_frame, frame_dimensions,
};
use crate::capture::buffer::{CapturedImage, PixelFormat};
use anyhow::{Context, Result};
use ffmpeg::{
    Dictionary, Packet, Rational, codec, encoder, filter,
    format::Pixel,
    frame,
    rescale::TIME_BASE,
    software::scaling::{context::Context as Scaler, flag::Flags as ScalingFlags},
};
use ffmpeg_next as ffmpeg;
use std::path::Path;

pub struct HardwareFrame {
    mapping: Dmabuf,
    surface: frame::Video,
}

impl HardwareFrame {
    pub(crate) fn dmabuf(&self) -> &Dmabuf {
        &self.mapping
    }

    pub fn dimensions(&self) -> (u32, u32) {
        let (width, height) = self.mapping.dimensions();
        (width as u32, height as u32)
    }

    pub fn matches_drm_fourcc(&self, fourcc: u32) -> bool {
        self.mapping.format() == fourcc
    }

    fn into_surface(self) -> Result<frame::Video> {
        fence::wait_written(&self.mapping)?;
        // Unmap before passing the surface back to VA-API, also on the error path.
        Ok(self.surface)
    }
}

fn frame_rate(fps: u32) -> Result<(Rational, u32)> {
    let rate = i32::try_from(fps).context("Video frame rate exceeds i32")?;
    let gop = rate.checked_mul(2).context("Video GOP size exceeds i32")?;
    Ok((Rational(rate, 1), gop as u32))
}

struct SoftwareUpload {
    pixel: Pixel,
    scaler: Scaler,
    source: frame::Video,
    converted: frame::Video,
}

#[derive(Clone, Copy)]
pub struct EncoderOptions<'a> {
    pub input: (u32, u32),
    pub output: (u32, u32),
    pub fps: u32,
    pub bitrate_bits: usize,
    pub codec_name: &'a str,
    pub device_path: &'a Path,
}

fn open_device(path: &Path) -> Result<HardwareDevice> {
    (*FFMPEG).context("Failed to initialize FFmpeg")?;
    HardwareDevice::open(path)
}

/// The VA-API encoder itself, whatever its frames come from.
pub struct VideoEncoder {
    frames: HardwareFrames,
    encoder: ffmpeg::encoder::video::Encoder,
}

impl VideoEncoder {
    fn new(device: &HardwareDevice, options: &EncoderOptions<'_>) -> Result<Self> {
        let output = frame_dimensions(options.output.0, options.output.1)?;
        let (rate, gop) = frame_rate(options.fps)?;
        let frames = device.frames(Pixel::NV12, output)?;
        let codec = encoder::find_by_name(options.codec_name)
            .with_context(|| format!("{} is unavailable", options.codec_name))?;
        let mut video = frames.encoder(codec)?;
        video.set_time_base(TIME_BASE);
        video.set_frame_rate(Some(rate));
        video.set_bit_rate(options.bitrate_bits);
        video.set_gop(gop);
        video.set_max_b_frames(0);
        video.set_flags(codec::Flags::GLOBAL_HEADER);
        let mut settings = Dictionary::new();
        settings.set("low_power", "0");
        let encoder = video
            .open_with(settings)
            .with_context(|| format!("Failed to open {}", options.codec_name))?;
        Ok(Self { frames, encoder })
    }

    pub fn finish(&mut self) -> Result<Vec<Packet>> {
        self.encoder
            .send_eof()
            .context("Failed to finish VA-API encoder")?;
        self.receive_packets()
    }

    fn receive_packets(&mut self) -> Result<Vec<Packet>> {
        let mut packets = Vec::new();
        loop {
            let mut packet = Packet::empty();
            match self.encoder.receive_packet(&mut packet) {
                Ok(()) => {
                    packet.set_time_base(TIME_BASE);
                    packets.push(packet);
                }
                Err(ffmpeg::Error::Other { errno }) if errno == libc::EAGAIN => break,
                Err(ffmpeg::Error::Eof) => break,
                Err(error) => return Err(error).context("Failed to receive encoded packet"),
            }
        }
        Ok(packets)
    }

    pub fn codec(&self) -> &codec::Context {
        self.encoder.as_ref()
    }

    pub fn time_base(&self) -> Rational {
        TIME_BASE
    }
}

/// Encodes frames the compositor wrote straight into GPU memory.
pub struct DmabufEncoder {
    video: VideoEncoder,
    capture_frames: HardwareFrames,
    normal_filter: CaptureFilter,
    inverted_filter: CaptureFilter,
}

impl DmabufEncoder {
    pub fn new(options: &EncoderOptions<'_>, capture_format: Pixel) -> Result<Self> {
        let input = frame_dimensions(options.input.0, options.input.1)?;
        let output = frame_dimensions(options.output.0, options.output.1)?;
        let device = open_device(options.device_path)?;
        let capture_frames = device.frames(capture_format, input)?;
        let normal_filter = create_filter(&capture_frames, output, false)?;
        let inverted_filter = create_filter(&capture_frames, output, true)?;
        Ok(Self {
            video: VideoEncoder::new(&device, options)?,
            capture_frames,
            normal_filter,
            inverted_filter,
        })
    }

    pub fn video(&self) -> &VideoEncoder {
        &self.video
    }

    pub fn finish(&mut self) -> Result<Vec<Packet>> {
        self.video.finish()
    }

    pub fn allocate_capture_frame(&mut self) -> Result<HardwareFrame> {
        let surface = self.capture_frames.allocate()?;
        let mapping = Dmabuf::export(&surface, self.capture_frames.format())?;
        Ok(HardwareFrame { mapping, surface })
    }

    pub fn encode(
        &mut self,
        frame: HardwareFrame,
        timestamp_micros: i64,
        y_inverted: bool,
    ) -> Result<Vec<Packet>> {
        let mut surface = frame.into_surface()?;
        surface.set_pts(Some(timestamp_micros));
        let filter = if y_inverted {
            &mut self.inverted_filter
        } else {
            &mut self.normal_filter
        };
        filter.process(surface, |filtered| {
            self.video
                .encoder
                .send_frame(filtered)
                .context("Failed to submit converted VA-API frame")
        })?;

        self.video.receive_packets()
    }
}

/// Encodes captured pixels held in shared memory.
pub struct ImageEncoder {
    video: VideoEncoder,
    input: (u32, u32),
    software: Option<SoftwareUpload>,
}

impl ImageEncoder {
    pub fn new(options: &EncoderOptions<'_>) -> Result<Self> {
        frame_dimensions(options.input.0, options.input.1)?;
        let device = open_device(options.device_path)?;
        Ok(Self {
            video: VideoEncoder::new(&device, options)?,
            input: options.input,
            software: None,
        })
    }

    pub fn video(&self) -> &VideoEncoder {
        &self.video
    }

    pub fn finish(&mut self) -> Result<Vec<Packet>> {
        self.video.finish()
    }

    pub fn encode(&mut self, image: &CapturedImage, timestamp_micros: i64) -> Result<Vec<Packet>> {
        let (input_width, input_height) = self.input;
        anyhow::ensure!(
            (image.width, image.height) == (input_width, input_height),
            "Captured image dimensions changed to {}x{}",
            image.width,
            image.height
        );
        let pixel = match image.format {
            PixelFormat::Argb8888 => Pixel::BGRA,
            PixelFormat::Xrgb8888 => Pixel::BGRZ,
            PixelFormat::Abgr8888 => Pixel::RGBA,
            PixelFormat::Xbgr8888 => Pixel::RGBZ,
        };
        let recreate = self
            .software
            .as_ref()
            .is_none_or(|software| software.pixel != pixel);
        if recreate {
            let (output_width, output_height) = self.video.frames.dimensions();
            self.software = Some(SoftwareUpload {
                pixel,
                scaler: Scaler::get(
                    pixel,
                    input_width,
                    input_height,
                    Pixel::NV12,
                    output_width,
                    output_height,
                    ScalingFlags::BILINEAR,
                )
                .context("Failed to create software upload scaler")?,
                source: alloc_zeroed_video_frame(pixel, input_width, input_height)?,
                converted: alloc_zeroed_video_frame(Pixel::NV12, output_width, output_height)?,
            });
        }
        let software = self
            .software
            .as_mut()
            .context("Software upload state disappeared")?;
        let destination_stride = software.source.stride(0);
        let source_stride = image.stride as usize;
        let row_bytes = usize::try_from(image.width)
            .ok()
            .and_then(|width| width.checked_mul(4))
            .context("Captured image row byte size overflow")?;
        anyhow::ensure!(
            destination_stride >= row_bytes,
            "FFmpeg source stride {destination_stride} is shorter than row {row_bytes}"
        );
        let destination = software.source.data_mut(0);
        for row in 0..image.height as usize {
            let source_start = row * source_stride;
            let destination_start = row * destination_stride;
            destination[destination_start..destination_start + row_bytes]
                .copy_from_slice(&image.data[source_start..source_start + row_bytes]);
        }
        software.source.set_pts(Some(timestamp_micros));
        software
            .scaler
            .run(&software.source, &mut software.converted)
            .context("Failed to convert captured pixels")?;
        let mut hardware = self.video.frames.upload(&software.converted)?;
        hardware.set_pts(Some(timestamp_micros));
        self.video
            .encoder
            .send_frame(&hardware)
            .context("Failed to submit uploaded VA-API frame")?;
        self.video.receive_packets()
    }
}

struct CaptureFilter {
    source: filter::Context,
    sink: filter::Context,
    // Both contexts borrow nodes owned by this graph. Never reconfigure it after lookup.
    _graph: filter::Graph,
}

impl CaptureFilter {
    // The graph contains the buffer source named "in"; only connect it to a buffersink.
    fn connect(mut graph: filter::Graph, chain: &str, sink_options: &str) -> Result<Self> {
        graph
            .add(
                &filter::find("buffersink").context("FFmpeg buffer sink unavailable")?,
                "out",
                sink_options,
            )
            .context("Failed to create capture filter sink")?;
        graph.output("in", 0)?.input("out", 0)?.parse(chain)?;
        graph.validate().context("Invalid capture filter graph")?;
        Ok(Self {
            source: graph.get("in").context("Missing capture filter source")?,
            sink: graph.get("out").context("Missing capture filter sink")?,
            _graph: graph,
        })
    }

    fn process(
        &mut self,
        mut frame: frame::Video,
        mut send: impl FnMut(&frame::Video) -> Result<()>,
    ) -> Result<()> {
        self.source
            .source()
            .add(&frame)
            .context("Failed to submit captured VA-API frame")?;
        // The source retains its own reference. Sink::frame unrefs the old contents before each pull.
        loop {
            match self.sink.sink().frame(&mut frame) {
                Ok(()) => send(&frame)?,
                Err(ffmpeg::Error::Other { errno }) if errno == libc::EAGAIN => return Ok(()),
                Err(error) => return Err(error).context("Failed to receive filtered VA-API frame"),
            }
        }
    }
}

fn create_filter(
    frames: &HardwareFrames,
    (output_width, output_height): (i32, i32),
    y_inverted: bool,
) -> Result<CaptureFilter> {
    let graph = frames.source_graph(TIME_BASE)?;
    let scale = format!("scale_vaapi=w={output_width}:h={output_height}:format=nv12");
    let chain = if y_inverted {
        format!("{scale},transpose_vaapi=dir=vflip")
    } else {
        scale
    };
    CaptureFilter::connect(graph, &chain, "pixel_formats=vaapi")
}

#[cfg(test)]
#[path = "hardware_test.rs"]
pub(crate) mod tests;
