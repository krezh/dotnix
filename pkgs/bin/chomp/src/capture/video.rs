//! Native screen recording management.

use anyhow::{Context, Result};
use ffmpeg_next as ffmpeg;
use std::fs::{self, OpenOptions};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use wayland_client::{Connection, protocol::wl_output};

use super::video_ipc::{
    self, RecordingCommand, RecordingListener, RecordingMode, RecordingReply, RecordingStatus,
    RecordingTarget,
};
use crate::cli::{RecordingOptions, Settings};
use crate::compositor::{
    Screencopy, get_outputs,
    protocol::{
        CaptureTimeout, VideoCapture,
        outputs::{OutputInfo, find_outputs_for_rect},
    },
};
use crate::render::Rect;
use crate::replay::hardware::{DmabufEncoder, EncoderOptions, ImageEncoder};

const TARGET_BITS_PER_PIXEL: f64 = 0.35;
const MIN_BITRATE_MB: u64 = 5;
const MAX_BITRATE_MB: u64 = 25;

pub fn recording(_settings: &Settings) -> Result<Option<RecordingStatus>> {
    if !video_ipc::socket_exists()? {
        return Ok(None);
    }
    match video_ipc::request(RecordingCommand::Status)? {
        RecordingReply::Status(status) => Ok(Some(status)),
        RecordingReply::Stopped { .. } => {
            anyhow::bail!("Recorder returned an invalid status reply")
        }
    }
}

pub struct StoppedRecording {
    pub output: PathBuf,
    pub clipboard: bool,
}

pub fn stop_recording(_settings: &Settings) -> Result<StoppedRecording> {
    anyhow::ensure!(video_ipc::socket_exists()?, "No recording active");
    match video_ipc::request(RecordingCommand::Stop)? {
        RecordingReply::Stopped { output, clipboard } => Ok(StoppedRecording { output, clipboard }),
        RecordingReply::Status(_) => anyhow::bail!("Recorder returned an invalid stop reply"),
    }
}

pub fn start_recording(
    settings: &Settings,
    mode: RecordingMode,
    geometry: Option<&str>,
    monitor: Option<&str>,
    output_file: &Path,
    to_clipboard: bool,
) -> Result<()> {
    if video_ipc::socket_exists()? {
        if let Ok(RecordingReply::Status(status)) = video_ipc::request(RecordingCommand::Status) {
            anyhow::bail!(
                "A recording is already active at {}",
                status.output.display()
            );
        }
    }

    let executable = std::env::current_exe().context("Failed to locate the chomp executable")?;
    let output_file = absolute_path(output_file)?;
    let mut command = Command::new(&executable);
    command
        .arg("--recording-service")
        .arg("--recording-output")
        .arg(&output_file)
        .arg("--recording-mode")
        .arg(mode.as_str())
        .stdin(Stdio::null())
        .stdout(Stdio::null());
    if let Some(cursor) = settings.cursor {
        command.arg("--cursor").arg(cursor.to_string());
    }
    if let Some(geometry) = geometry {
        command.arg("--recording-geometry").arg(geometry);
    }
    if let Some(monitor) = monitor {
        command.arg("--recording-monitor").arg(monitor);
    }
    if to_clipboard {
        command.arg("--clipboard");
    }
    let mut child = command
        .spawn()
        .context("Failed to start the native recorder")?;
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(status) = child
            .try_wait()
            .context("Failed to inspect recorder startup")?
        {
            anyhow::bail!("Native recorder exited during startup with {status}");
        }
        if let Ok(RecordingReply::Status(status)) = video_ipc::request(RecordingCommand::Status) {
            if status.output == output_file {
                return Ok(());
            }
            let _ = child.kill();
            anyhow::bail!(
                "A recording is already active at {}",
                status.output.display()
            );
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            anyhow::bail!("Native recorder did not become ready within 10s");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

pub fn run_recording_service(
    settings: Settings,
    mode: RecordingMode,
    geometry: Option<String>,
    monitor: Option<String>,
    output: PathBuf,
) -> Result<()> {
    let connection = Connection::connect_to_env().context("Failed to connect to Wayland")?;
    let outputs = get_outputs(&connection)?;
    let target = match (geometry, &monitor) {
        (Some(geometry), None) => Rect::from_geometry_string(&geometry)?,
        (None, Some(monitor)) => {
            outputs
                .iter()
                .find(|output| &output.name == monitor)
                .with_context(|| format!("Output {monitor} was not found"))?
                .logical
        }
        _ => anyhow::bail!("The native recorder requires one geometry or output"),
    };
    let recording_target = RecordingTarget {
        mode,
        geometry: target.to_geometry_string(),
        monitor,
    };
    let covering = find_outputs_for_rect(&outputs, target)?;
    if covering.len() == 1 && covering[0].0.transform == wl_output::Transform::Normal {
        let (output_info, overlap) = covering[0];
        let local = Rect::new(
            overlap.x - output_info.logical.x,
            overlap.y - output_info.logical.y,
            overlap.width,
            overlap.height,
        );
        // Only setup may fall back. Once a recording has begun, starting over would replace it.
        match DmabufSource::open(&connection, &output_info.output, local, &settings) {
            Ok((source, first)) => {
                return record(source, first, &settings, &output, recording_target);
            }
            Err(error) => {
                log::warn!("DMA-BUF recording unavailable, using SHM capture: {error:#}");
            }
        }
    }
    let (source, first) = ImageSource::open(&connection, &outputs, target, &settings)?;
    record(source, first, &settings, &output, recording_target)
}

/// Where a recording gets its encoded frames.
trait FrameSource {
    fn stream(&self) -> (&ffmpeg::codec::Context, ffmpeg::Rational);
    fn next_packets(&mut self) -> Result<Vec<ffmpeg::Packet>>;
    fn finish(&mut self) -> Result<Vec<ffmpeg::Packet>>;
}

struct DmabufSource<'a> {
    capture: VideoCapture,
    output: &'a wl_output::WlOutput,
    region: Rect,
    encoder: DmabufEncoder,
}

impl<'a> DmabufSource<'a> {
    /// Captures and encodes a first frame, so whatever the GPU path cannot do shows up here.
    fn open(
        connection: &Connection,
        output: &'a wl_output::WlOutput,
        region: Rect,
        settings: &Settings,
    ) -> Result<(Self, Vec<ffmpeg::Packet>)> {
        let mut capture = VideoCapture::new(connection, settings.recording.cursor)?;
        let (width, height, fourcc) = capture.probe_region(output, region)?;
        let encoder = DmabufEncoder::new(
            &encoder_options(settings, width, height)?,
            drm_pixel_format(fourcc)?,
        )?;
        let mut source = Self {
            capture,
            output,
            region,
            encoder,
        };
        let first = source.next_packets()?;
        Ok((source, first))
    }
}

impl FrameSource for DmabufSource<'_> {
    fn stream(&self) -> (&ffmpeg::codec::Context, ffmpeg::Rational) {
        let video = self.encoder.video();
        (video.codec(), video.time_base())
    }

    fn next_packets(&mut self) -> Result<Vec<ffmpeg::Packet>> {
        let frame = self.encoder.allocate_capture_frame()?;
        let (timestamp, y_inverted) =
            self.capture
                .capture_region(self.output, self.region, &frame)?;
        self.encoder.encode(frame, timestamp, y_inverted)
    }

    fn finish(&mut self) -> Result<Vec<ffmpeg::Packet>> {
        self.encoder.finish()
    }
}

struct ImageSource<'a> {
    capture: Screencopy,
    outputs: &'a [OutputInfo],
    target: Rect,
    encoder: ImageEncoder,
    epoch: Instant,
}

impl<'a> ImageSource<'a> {
    fn open(
        connection: &Connection,
        outputs: &'a [OutputInfo],
        target: Rect,
        settings: &Settings,
    ) -> Result<(Self, Vec<ffmpeg::Packet>)> {
        let mut capture = Screencopy::new(connection, settings.recording.cursor)?;
        let image = super::capture_region(&mut capture, outputs, target)?;
        let mut encoder =
            ImageEncoder::new(&encoder_options(settings, image.width, image.height)?)?;
        let epoch = Instant::now();
        let first = encoder.encode(&image, 0)?;
        let source = Self {
            capture,
            outputs,
            target,
            encoder,
            epoch,
        };
        Ok((source, first))
    }
}

impl FrameSource for ImageSource<'_> {
    fn stream(&self) -> (&ffmpeg::codec::Context, ffmpeg::Rational) {
        let video = self.encoder.video();
        (video.codec(), video.time_base())
    }

    fn next_packets(&mut self) -> Result<Vec<ffmpeg::Packet>> {
        let image = super::capture_region(&mut self.capture, self.outputs, self.target)?;
        self.encoder
            .encode(&image, self.epoch.elapsed().as_micros() as i64)
    }

    fn finish(&mut self) -> Result<Vec<ffmpeg::Packet>> {
        self.encoder.finish()
    }
}

fn encoder_options(settings: &Settings, width: u32, height: u32) -> Result<EncoderOptions<'_>> {
    let recording = &settings.recording;
    let output = output_dimensions(recording, width, height)?;
    Ok(EncoderOptions {
        input: (width, height),
        output,
        fps: recording.max_fps,
        bitrate_bits: resolve_bitrate_bytes(recording, output.0, output.1)? * 8,
        codec_name: codec_name(&recording.codec)?,
        device_path: Path::new(&settings.replay.dri_device),
    })
}

fn record(
    mut source: impl FrameSource,
    first: Vec<ffmpeg::Packet>,
    settings: &Settings,
    output: &Path,
    target: RecordingTarget,
) -> Result<()> {
    let clipboard = settings.request.to_clipboard();
    let (codec, time_base) = source.stream();
    let mut writer = VideoWriter::new(output, codec, time_base)?;
    let control = RecordingListener::bind(output, clipboard, target)?;
    writer.write(first)?;
    run_session(
        &mut source,
        writer,
        || control.poll(),
        Duration::from_secs_f64(1.0 / settings.recording.max_fps as f64),
        output,
        clipboard,
    )
}

/// Records until a client asks to stop. An error ends the recording but keeps what it has so far.
fn run_session(
    source: &mut impl FrameSource,
    mut writer: VideoWriter,
    mut poll: impl FnMut() -> Result<Option<UnixStream>>,
    frame_interval: Duration,
    output: &Path,
    clipboard: bool,
) -> Result<()> {
    let ended = (|| {
        loop {
            if let Some(client) = poll()? {
                return Ok(client);
            }
            let started = Instant::now();
            match source.next_packets() {
                Ok(packets) => writer.write(packets)?,
                // A sleeping monitor draws nothing. Go back to listening for Stop.
                Err(error) if error.is::<CaptureTimeout>() => {
                    log::debug!("Skipped a frame: {error:#}");
                    continue;
                }
                Err(error) => return Err(error),
            }
            if let Some(remaining) = frame_interval.checked_sub(started.elapsed()) {
                std::thread::sleep(remaining);
            }
        }
    })();
    let flushed = source.finish().and_then(|packets| writer.write(packets));
    let saved = writer.finish();
    match ended {
        Ok(mut client) => {
            let result = saved.and(flushed);
            let reply = video_ipc::reply_stopped(&mut client, &result, output, clipboard);
            result?;
            reply
        }
        Err(error) => Err(match saved {
            Ok(()) => error.context(format!(
                "Recording ended early, saved to {}",
                output.display()
            )),
            Err(save) => error.context(format!(
                "Recording ended early and could not be saved: {save:#}"
            )),
        }),
    }
}

struct VideoWriter {
    context: ffmpeg::format::context::Output,
    stream_index: usize,
    input_time_base: ffmpeg::Rational,
    first_timestamp: Option<i64>,
    output: PathBuf,
    temporary: PathBuf,
    finished: bool,
}

impl VideoWriter {
    fn new(
        output: &Path,
        encoder: &ffmpeg::codec::Context,
        input_time_base: ffmpeg::Rational,
    ) -> Result<Self> {
        anyhow::ensure!(
            output
                .extension()
                .is_some_and(|extension| extension == "mp4"),
            "Recording output must use the .mp4 extension"
        );
        if let Some(parent) = output
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            fs::create_dir_all(parent)
                .with_context(|| format!("Failed to create {}", parent.display()))?;
        }
        let temporary = output.with_extension(format!("mp4.part-{}", std::process::id()));
        let mut context = ffmpeg::format::output_as(&temporary, "mp4")
            .context("Failed to create recording MP4")?;
        let stream_index = (|| -> Result<_> {
            let mut stream = context
                .add_stream_with(encoder)
                .context("Failed to add recording video stream")?;
            stream.set_time_base(input_time_base);
            // Without a following timestamp, MP4 needs the rate to infer a missing final duration.
            stream.set_avg_frame_rate(encoder.frame_rate());
            let index = stream.index();
            context
                .write_header()
                .context("Failed to write MP4 header")?;
            Ok(index)
        })()
        .inspect_err(|_| {
            let _ = fs::remove_file(&temporary);
        })?;
        Ok(Self {
            context,
            stream_index,
            input_time_base,
            first_timestamp: None,
            output: output.to_path_buf(),
            temporary,
            finished: false,
        })
    }

    fn write(&mut self, packets: Vec<ffmpeg::Packet>) -> Result<()> {
        let output_time_base = self
            .context
            .stream(self.stream_index)
            .context("Recording stream disappeared")?
            .time_base();
        for mut packet in packets {
            let timestamp = packet.dts().or_else(|| packet.pts()).unwrap_or(0);
            let first = *self.first_timestamp.get_or_insert(timestamp);
            packet.set_pts(packet.pts().map(|value| value - first));
            packet.set_dts(packet.dts().map(|value| value - first));
            packet.set_stream(self.stream_index);
            packet.rescale_ts(self.input_time_base, output_time_base);
            packet.set_position(-1);
            packet
                .write_interleaved(&mut self.context)
                .context("Failed to write recording packet")?;
        }
        Ok(())
    }

    fn finish(mut self) -> Result<()> {
        self.context
            .write_trailer()
            .context("Failed to finish recording MP4")?;
        OpenOptions::new()
            .read(true)
            .open(&self.temporary)?
            .sync_all()?;
        fs::rename(&self.temporary, &self.output)
            .with_context(|| format!("Failed to publish {}", self.output.display()))?;
        self.finished = true;
        Ok(())
    }
}

impl Drop for VideoWriter {
    fn drop(&mut self) {
        if !self.finished {
            let _ = fs::remove_file(&self.temporary);
        }
    }
}

fn absolute_path(path: &Path) -> Result<PathBuf> {
    if path.is_absolute() {
        return Ok(path.to_path_buf());
    }
    Ok(std::env::current_dir()
        .context("Failed to resolve the current directory")?
        .join(path))
}

fn codec_name(codec: &str) -> Result<&'static str> {
    match codec {
        "" | "auto" | "avc" => Ok("h264_vaapi"),
        "hevc" => Ok("hevc_vaapi"),
        "vp8" => Ok("vp8_vaapi"),
        "vp9" => Ok("vp9_vaapi"),
        "av1" => Ok("av1_vaapi"),
        other => anyhow::bail!("Unsupported video codec {other}"),
    }
}

fn output_dimensions(options: &RecordingOptions, width: u32, height: u32) -> Result<(u32, u32)> {
    if options.encode_resolution.trim().is_empty() {
        return Ok((width, height));
    }
    parse_resolution(&options.encode_resolution)
        .with_context(|| format!("Invalid encoder resolution {}", options.encode_resolution))
}

fn drm_pixel_format(fourcc: u32) -> Result<ffmpeg::format::Pixel> {
    use drm::buffer::DrmFourcc;
    match DrmFourcc::try_from(fourcc)
        .map_err(|_| anyhow::anyhow!("Unknown DRM format {fourcc:#x}"))?
    {
        DrmFourcc::Xrgb8888 => Ok(ffmpeg::format::Pixel::BGRZ),
        DrmFourcc::Argb8888 => Ok(ffmpeg::format::Pixel::BGRA),
        format => anyhow::bail!("Unsupported DMA-BUF capture format {format:?}"),
    }
}

fn resolve_bitrate(options: &RecordingOptions, width: u32, height: u32) -> String {
    if !options.bitrate.is_empty() {
        return options.bitrate.clone();
    }
    let pixels_per_second = width as f64 * height as f64 * options.max_fps as f64;
    let bytes_per_second = pixels_per_second * TARGET_BITS_PER_PIXEL / 8.0;
    let megabytes = (bytes_per_second / 1_000_000.0).round() as u64;
    format!("{} MB", megabytes.clamp(MIN_BITRATE_MB, MAX_BITRATE_MB))
}

fn resolve_bitrate_bytes(options: &RecordingOptions, width: u32, height: u32) -> Result<usize> {
    let value = resolve_bitrate(options, width, height);
    let mut parts = value.split_whitespace();
    let amount: f64 = parts
        .next()
        .context("Missing bitrate value")?
        .parse()
        .context("Invalid bitrate value")?;
    let multiplier = match parts.next().unwrap_or("B").to_ascii_lowercase().as_str() {
        "b" => 1.0,
        "kb" => 1_000.0,
        "mb" => 1_000_000.0,
        other => anyhow::bail!("Unsupported bitrate unit {other}"),
    };
    Ok((amount * multiplier) as usize)
}

fn parse_resolution(resolution: &str) -> Option<(u32, u32)> {
    let (width, height) = resolution.split_once('x')?;
    Some((width.trim().parse().ok()?, height.trim().parse().ok()?))
}

#[cfg(test)]
#[path = "video_test.rs"]
mod tests;
