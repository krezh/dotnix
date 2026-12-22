use anyhow::{Context, Result};
use ffmpeg_next as ffmpeg;
use std::collections::VecDeque;
use std::fs::{self, OpenOptions};
use std::path::PathBuf;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use wayland_client::Connection;

use super::hardware::{DmabufEncoder, EncoderOptions, HardwareFrame};
use super::ipc::{ReplayStatus, ServiceState};
use super::parameters::ReplayParameters;
use crate::cli::Settings;
use crate::compositor::{
    self, CaptureHandle, Compositor, TaggedWindow,
    protocol::{
        foreign_toplevel::ForeignToplevelCapture, hyprland_toplevel::HyprlandToplevelCapture,
    },
};

/// The toplevel capture protocol of the running compositor.
enum ToplevelCapture {
    Hyprland(HyprlandToplevelCapture),
    Foreign(ForeignToplevelCapture),
}

impl ToplevelCapture {
    fn new(connection: &Connection, compositor: Compositor) -> Result<Self> {
        match compositor {
            Compositor::Hyprland => Ok(Self::Hyprland(HyprlandToplevelCapture::new(connection)?)),
            _ => Ok(Self::Foreign(ForeignToplevelCapture::new(connection)?)),
        }
    }

    fn probe_hardware(&mut self, handle: &CaptureHandle) -> Result<(u32, u32, u32)> {
        match (self, handle) {
            (Self::Hyprland(capture), CaptureHandle::Hyprland(handle)) => {
                capture.probe_hardware(*handle)
            }
            (Self::Foreign(capture), CaptureHandle::Foreign(identifier)) => {
                capture.probe_hardware(identifier)
            }
            _ => anyhow::bail!("The window's handle does not fit the capture protocol"),
        }
    }

    fn capture_hardware(
        &mut self,
        handle: &CaptureHandle,
        hardware: &HardwareFrame,
    ) -> Result<(i64, bool)> {
        match (self, handle) {
            (Self::Hyprland(capture), CaptureHandle::Hyprland(handle)) => {
                capture.capture_hardware(*handle, hardware)
            }
            (Self::Foreign(capture), CaptureHandle::Foreign(identifier)) => {
                capture.capture_hardware(identifier, hardware)
            }
            _ => anyhow::bail!("The window's handle does not fit the capture protocol"),
        }
    }
}

pub struct SavedReplay {
    pub path: PathBuf,
    pub duration: Duration,
}

// Start a batch at each keyframe, or mid-GOP if a save still holds the previous batch.
struct PacketBatch {
    packets: Vec<ffmpeg::Packet>,
    start_micros: i64,
    end_micros: i64,
    bytes: u64,
}

impl PacketBatch {
    fn starts_with_keyframe(&self) -> bool {
        self.packets[0].is_key()
    }
}

struct ReplaySnapshot {
    batches: Vec<Arc<PacketBatch>>,
    duration: Duration,
}

impl ReplaySnapshot {
    fn packets(&self) -> impl Iterator<Item = &ffmpeg::Packet> {
        self.batches.iter().flat_map(|batch| &batch.packets)
    }
}

struct PacketRing {
    batches: VecDeque<Arc<PacketBatch>>,
    duration_micros: i64,
    bytes: u64,
    max_bytes: u64,
    waiting_for_keyframe: bool,
}

impl PacketRing {
    fn new(duration: Duration) -> Self {
        Self {
            batches: VecDeque::new(),
            duration_micros: duration.as_micros() as i64,
            bytes: 0,
            max_bytes: u64::MAX,
            waiting_for_keyframe: false,
        }
    }

    fn push(&mut self, packet: ffmpeg::Packet, timestamp_micros: i64) {
        if self.waiting_for_keyframe {
            if !packet.is_key() {
                return;
            }
            self.waiting_for_keyframe = false;
        }
        let size = packet.size() as u64;
        self.bytes += size;
        let tail = self.batches.back_mut().filter(|_| !packet.is_key());
        if let Some(batch) = tail.and_then(Arc::get_mut) {
            batch.packets.push(packet);
            batch.end_micros = timestamp_micros;
            batch.bytes += size;
        } else {
            self.batches.push_back(Arc::new(PacketBatch {
                packets: vec![packet],
                start_micros: timestamp_micros,
                end_micros: timestamp_micros,
                bytes: size,
            }));
        }
        self.trim_duration();
        while self.bytes > self.max_bytes {
            let Some(retain) = self
                .batches
                .iter()
                .enumerate()
                .skip(1)
                .find(|(_, batch)| batch.starts_with_keyframe())
                .map(|(index, _)| index)
            else {
                self.clear();
                self.waiting_for_keyframe = true;
                break;
            };
            self.drain_before(retain);
        }
    }

    fn set_duration(&mut self, duration: Duration) {
        self.duration_micros = duration.as_micros() as i64;
        self.trim_duration();
    }

    fn keyframe_at_cutoff(&self, cutoff: i64) -> usize {
        self.batches
            .iter()
            .rposition(|batch| batch.start_micros <= cutoff && batch.starts_with_keyframe())
            .unwrap_or(0)
    }

    fn trim_duration(&mut self) {
        if let Some(last) = self.batches.back() {
            let cutoff = last.end_micros.saturating_sub(self.duration_micros);
            self.drain_before(self.keyframe_at_cutoff(cutoff));
        }
    }

    fn snapshot(&self, duration: Option<Duration>) -> Option<ReplaySnapshot> {
        let end = self.batches.back()?.end_micros;
        let start = duration.map_or(0, |requested| {
            self.keyframe_at_cutoff(end.saturating_sub(requested.as_micros() as i64))
        });
        let elapsed = end.saturating_sub(self.batches[start].start_micros);
        Some(ReplaySnapshot {
            batches: self.batches.range(start..).cloned().collect(),
            duration: Duration::from_micros(elapsed as u64),
        })
    }

    fn set_max_bytes(&mut self, max_bytes: u64) {
        self.max_bytes = max_bytes;
    }

    fn drain_before(&mut self, retain: usize) {
        for batch in self.batches.drain(..retain) {
            self.bytes -= batch.bytes;
        }
    }

    fn clear(&mut self) {
        self.batches.clear();
        self.bytes = 0;
    }

    fn buffered_duration(&self) -> Duration {
        let (Some(first), Some(last)) = (self.batches.front(), self.batches.back()) else {
            return Duration::ZERO;
        };
        Duration::from_micros(last.end_micros.saturating_sub(first.start_micros) as u64)
    }
}

struct SharedCapture {
    status: ReplayStatus,
    ring: PacketRing,
    parameters: Option<ReplayParameters>,
}

struct CaptureWorker {
    stop: Arc<AtomicBool>,
    shared: Arc<Mutex<SharedCapture>>,
    thread: Option<JoinHandle<()>>,
}

pub struct ReplayController {
    settings: Settings,
    worker: Option<CaptureWorker>,
}

impl ReplayController {
    pub fn new(settings: Settings) -> Result<Self> {
        Ok(Self {
            settings,
            worker: None,
        })
    }

    pub fn start(&mut self) -> Result<()> {
        let worker_finished = self
            .worker
            .as_ref()
            .is_some_and(|worker| worker.thread.as_ref().is_some_and(JoinHandle::is_finished));
        if worker_finished {
            self.stop()?;
        }
        if self.worker.is_some() {
            return Ok(());
        }
        compositor::check_replay(compositor::detect_compositor(), &self.settings.replay)?;

        let duration = Duration::from_secs(self.settings.replay.duration_seconds as u64);
        let shared = Arc::new(Mutex::new(SharedCapture {
            status: ReplayStatus {
                state: ServiceState::WaitingForTarget,
                target: None,
                target_app: None,
                target_title: None,
                duration_seconds: self.settings.replay.duration_seconds,
                buffered_millis: 0,
                buffered_bytes: 0,
                message: None,
            },
            ring: PacketRing::new(duration),
            parameters: None,
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let thread_shared = shared.clone();
        let thread_stop = stop.clone();
        let settings = self.settings.clone();
        let handle = thread::Builder::new()
            .name("chomp-replay-capture".to_string())
            .spawn(move || {
                if let Err(error) = capture_loop(&settings, &thread_shared, &thread_stop) {
                    let mut shared = thread_shared
                        .lock()
                        .unwrap_or_else(|lock| lock.into_inner());
                    shared.status.state = ServiceState::Failed;
                    shared.status.message = Some(format!("{error:#}"));
                }
            })
            .context("Failed to start replay capture thread")?;
        self.worker = Some(CaptureWorker {
            stop,
            shared,
            thread: Some(handle),
        });
        Ok(())
    }

    pub fn stop(&mut self) -> Result<()> {
        let Some(mut worker) = self.worker.take() else {
            return Ok(());
        };
        worker.stop.store(true, Ordering::Release);
        if let Some(handle) = worker.thread.take() {
            handle
                .join()
                .map_err(|_| anyhow::anyhow!("Replay capture thread panicked"))?;
        }
        Ok(())
    }

    pub fn status(&self) -> ReplayStatus {
        let Some(worker) = &self.worker else {
            return ReplayStatus {
                state: ServiceState::Suspended,
                target: None,
                target_app: None,
                target_title: None,
                duration_seconds: self.settings.replay.duration_seconds,
                buffered_millis: 0,
                buffered_bytes: 0,
                message: None,
            };
        };
        worker
            .shared
            .lock()
            .unwrap_or_else(|lock| lock.into_inner())
            .status
            .clone()
    }

    pub fn configure(&mut self, duration_seconds: u32) -> Result<ReplayStatus> {
        anyhow::ensure!(
            (5..=600).contains(&duration_seconds),
            "capture.replay.duration_seconds must be between 5 and 600"
        );
        let duration = Duration::from_secs(duration_seconds as u64);
        self.settings.replay.duration_seconds = duration_seconds;
        if let Some(worker) = &self.worker {
            let mut shared = worker
                .shared
                .lock()
                .map_err(|_| anyhow::anyhow!("Replay buffer lock is poisoned"))?;
            shared.ring.set_duration(duration);
            shared.status.duration_seconds = duration_seconds;
            update_status(&mut shared);
            Ok(shared.status.clone())
        } else {
            Ok(self.status())
        }
    }

    pub fn save(
        &self,
        output: Option<PathBuf>,
        duration_seconds: Option<u32>,
    ) -> Result<SavedReplay> {
        let worker = self
            .worker
            .as_ref()
            .context("Instant replay is not running")?;
        let (snapshot, parameters) = {
            let shared = worker
                .shared
                .lock()
                .map_err(|_| anyhow::anyhow!("Replay buffer lock is poisoned"))?;
            let parameters = shared
                .parameters
                .as_ref()
                .context("Replay encoder is waiting for a tagged game")?;
            let requested = duration_seconds.map(|s| Duration::from_secs(s as u64));
            let snapshot = shared
                .ring
                .snapshot(requested)
                .context("Replay buffer is empty")?;
            (snapshot, parameters.snapshot()?)
        };
        let output = match output {
            Some(path) => path,
            None => crate::unique_output_path(&self.settings.save_path, "mp4")?,
        };
        mux_replay(&output, &snapshot, parameters)?;
        Ok(SavedReplay {
            path: output,
            duration: snapshot.duration,
        })
    }
}

impl Drop for ReplayController {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

fn capture_loop(
    settings: &Settings,
    shared: &Arc<Mutex<SharedCapture>>,
    stop: &AtomicBool,
) -> Result<()> {
    let connection = Connection::connect_to_env().context("Failed to connect to Wayland")?;
    let running = compositor::detect_compositor();
    compositor::check_replay(running, &settings.replay)?;
    let mut capture = ToplevelCapture::new(&connection, running)?;
    let frame_interval = Duration::from_secs_f64(1.0 / settings.recording.max_fps as f64);
    let mut encoder: Option<DmabufEncoder> = None;
    let mut current_address: Option<String> = None;
    let mut target_missing_since = None;

    while !stop.load(Ordering::Acquire) {
        let loop_started = Instant::now();
        let windows = compositor::replay_windows(running, &settings.replay)?;
        let selected = select_target(&windows, current_address.as_deref());

        let Some(window) = selected else {
            let missing_since = target_missing_since.get_or_insert_with(Instant::now);
            let retaining = current_address.is_some()
                && missing_since.elapsed()
                    < Duration::from_secs(settings.replay.retain_after_exit_seconds as u64);
            let mut state = shared.lock().unwrap_or_else(|lock| lock.into_inner());
            state.status.state = if retaining {
                ServiceState::RetainingAfterExit
            } else {
                state.ring.clear();
                state.parameters = None;
                state.status.target = None;
                state.status.target_app = None;
                state.status.target_title = None;
                state.status.message = None;
                encoder = None;
                current_address = None;
                ServiceState::WaitingForTarget
            };
            update_status(&mut state);
            drop(state);
            thread::sleep(Duration::from_millis(250));
            continue;
        };

        target_missing_since = None;
        let target_changed = current_address.as_deref() != Some(window.address.as_str());
        if target_changed {
            let (width, height, fourcc) = match capture.probe_hardware(&window.capture_handle) {
                Ok(probe) => probe,
                Err(error) => {
                    let mut state = shared.lock().unwrap_or_else(|lock| lock.into_inner());
                    state.status.state = ServiceState::WaitingForTarget;
                    state.status.target = Some(format!(
                        "{} — {} ({})",
                        window.class, window.title, window.address
                    ));
                    state.status.target_app = Some(window.class.clone());
                    state.status.target_title = Some(window.title.clone());
                    state.status.message = Some(format!("Waiting for capture target: {error:#}"));
                    drop(state);
                    thread::sleep(Duration::from_millis(250));
                    continue;
                }
            };
            let capture_format = drm_pixel_format(fourcc)?;
            let bitrate = resolve_bitrate_bytes(
                &settings.recording.bitrate,
                width,
                height,
                settings.recording.max_fps,
            )?;
            let next = DmabufEncoder::new(
                &EncoderOptions {
                    input: (width, height),
                    output: (width, height),
                    fps: settings.recording.max_fps,
                    bitrate_bits: bitrate * 8,
                    codec_name: "h264_vaapi",
                    device_path: std::path::Path::new(&settings.replay.dri_device),
                },
                capture_format,
            )?;
            let parameters =
                ReplayParameters::from_encoder(next.video().codec(), next.video().time_base())?;
            let mut state = shared.lock().unwrap_or_else(|lock| lock.into_inner());
            state.ring.clear();
            state.ring.set_max_bytes(
                bitrate as u64 * u64::from(settings.replay.duration_seconds) * 3 / 2,
            );
            state.parameters = Some(parameters);
            state.status.target = Some(format!(
                "{} — {} ({})",
                window.class, window.title, window.address
            ));
            state.status.target_app = Some(window.class.clone());
            state.status.target_title = Some(window.title.clone());
            state.status.message = None;
            encoder = Some(next);
            current_address = Some(window.address.clone());
        }

        let captured = {
            let encoder = encoder
                .as_mut()
                .context("Replay encoder was not initialized")?;
            let hardware_frame = encoder.allocate_capture_frame()?;
            match capture.capture_hardware(&window.capture_handle, &hardware_frame) {
                Ok((timestamp, y_inverted)) => Some((
                    encoder.encode(hardware_frame, timestamp, y_inverted)?,
                    timestamp,
                )),
                Err(error) if error.to_string().starts_with("Toplevel dimensions changed") => None,
                Err(error) => {
                    let mut state = shared.lock().unwrap_or_else(|lock| lock.into_inner());
                    state.status.state = ServiceState::WaitingForTarget;
                    state.status.message = Some(format!("Waiting for capture target: {error:#}"));
                    None
                }
            }
        };
        let Some((packets, fallback_timestamp)) = captured else {
            encoder = None;
            current_address = None;
            continue;
        };
        let mut state = shared.lock().unwrap_or_else(|lock| lock.into_inner());
        for packet in packets {
            let timestamp = packet.pts().unwrap_or(fallback_timestamp);
            state.ring.push(packet, timestamp);
        }
        state.status.state = ServiceState::Buffering;
        update_status(&mut state);
        drop(state);

        if let Some(remaining) = frame_interval.checked_sub(loop_started.elapsed()) {
            thread::sleep(remaining);
        }
    }
    Ok(())
}

fn select_target<'a>(
    windows: &'a [TaggedWindow],
    current_address: Option<&str>,
) -> Option<&'a TaggedWindow> {
    windows
        .iter()
        .filter(|window| window.focus_history_id >= 0)
        .min_by_key(|window| {
            (
                window.focus_history_id,
                Some(window.address.as_str()) != current_address,
            )
        })
        .or_else(|| {
            windows
                .iter()
                .find(|window| Some(window.address.as_str()) == current_address)
        })
        .or_else(|| windows.first())
}

fn update_status(shared: &mut SharedCapture) {
    shared.status.buffered_millis = shared.ring.buffered_duration().as_millis() as u64;
    shared.status.buffered_bytes = shared.ring.bytes;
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
fn resolve_bitrate_bytes(value: &str, width: u32, height: u32, fps: u32) -> Result<usize> {
    if !value.trim().is_empty() {
        let mut parts = value.split_whitespace();
        let amount: f64 = parts
            .next()
            .context("Missing bitrate value")?
            .parse()
            .context("Invalid bitrate value")?;
        let unit = parts.next().unwrap_or("B");
        let multiplier = match unit.to_ascii_lowercase().as_str() {
            "b" => 1.0,
            "kb" => 1_000.0,
            "mb" => 1_000_000.0,
            other => anyhow::bail!("Unsupported bitrate unit {other}"),
        };
        return Ok((amount * multiplier) as usize);
    }
    let bytes = width as f64 * height as f64 * fps as f64 * 0.35 / 8.0;
    Ok((bytes / 1_000_000.0).round().clamp(5.0, 25.0) as usize * 1_000_000)
}

fn mux_replay(
    output: &PathBuf,
    snapshot: &ReplaySnapshot,
    parameters: ReplayParameters,
) -> Result<()> {
    anyhow::ensure!(
        output
            .extension()
            .is_some_and(|extension| extension == "mp4"),
        "Replay output must use the .mp4 extension"
    );
    if let Some(parent) = output
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent)
            .with_context(|| format!("Failed to create {}", parent.display()))?;
    }
    let temporary = output.with_extension(format!("mp4.part-{}", std::process::id()));
    let result = (|| -> Result<()> {
        let mut context =
            ffmpeg::format::output_as(&temporary, "mp4").context("Failed to create replay MP4")?;
        let stream_index = parameters.add_stream(&mut context)?;
        // Single-stream replay: let MP4 rebase timestamps without mutating shared packets.
        let mut options = ffmpeg::Dictionary::new();
        options.set("avoid_negative_ts", "make_zero");
        options.set(
            "video_track_timescale",
            &parameters.time_base.denominator().to_string(),
        );
        anyhow::ensure!(
            context
                .write_header_with(options)
                .context("Failed to write MP4 header")?
                .iter()
                .next()
                .is_none(),
            "Unsupported replay MP4 options"
        );
        let stream = context
            .stream(stream_index)
            .context("Replay stream disappeared")?;
        anyhow::ensure!(
            stream.time_base() == parameters.time_base,
            "MP4 changed the replay time base"
        );
        snapshot
            .packets()
            .next()
            .and_then(|packet| packet.dts().or_else(|| packet.pts()))
            .context("Replay contains no initial timestamp")?;
        for packet in snapshot.packets() {
            // write_interleaved takes ownership even though its Rust receiver is &self.
            packet
                .write(&mut context)
                .context("Failed to write replay packet")?;
        }
        context
            .write_trailer()
            .context("Failed to finish replay MP4")?;
        OpenOptions::new().read(true).open(&temporary)?.sync_all()?;
        fs::rename(&temporary, output)
            .with_context(|| format!("Failed to publish {}", output.display()))?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

#[cfg(test)]
#[path = "capture_test.rs"]
mod tests;
