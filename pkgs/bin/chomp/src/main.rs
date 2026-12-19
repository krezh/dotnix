//! chomp: Enhanced region selector for Wayland
//!
//! A compositor-agnostic screen selection tool with features like:
//! - Interactive area selection with live preview
//! - Window and screen capture modes
//! - Native VA-API screen recording
//! - Native hardware-encoded instant replay for game windows, picked by a
//!   Hyprland tag or by umbriel app ID
//! - OCR text extraction with Tesseract
//! - Configurable appearance
//! - Multi-monitor support

#![deny(unsafe_code, unsafe_op_in_unsafe_fn, unfulfilled_lint_expectations)]

#[forbid(unsafe_code)]
mod capture;
#[forbid(unsafe_code)]
mod cli;
#[forbid(unsafe_code)]
mod compositor;
#[forbid(unsafe_code)]
mod config;
#[forbid(unsafe_code)]
mod ocr;
#[forbid(unsafe_code)]
mod render;
mod replay;
#[forbid(unsafe_code)]
mod system;
#[forbid(unsafe_code)]
mod theme;
#[forbid(unsafe_code)]
mod ui;
#[forbid(unsafe_code)]
mod upload;

use anyhow::{Context, Result};
use clap::Parser;
use cli::{Args, Settings};
use config::Config;
use std::io::Write;
use std::path::{Path, PathBuf};

pub const APP_NAME: &str = "chomp";

fn main() -> Result<()> {
    let args = Args::parse();

    if let Some(shell) = args.generate_completions {
        Args::generate_completions(shell);
        return Ok(());
    }

    // The detached process serving an upload notification's action button.
    if let Some(action) = args.await_notification_action.as_deref() {
        let [title, message, url] = action else {
            anyhow::bail!("--await-notification-action takes a title, a message and a URL");
        };
        ui::Notifier::await_action(title, message, url);
        return Ok(());
    }

    // Handle config generation early (doesn't need the rest of the setup)
    if args.generate_config {
        let config_path = Config::default_config_path();
        if !args.force && config_path.exists() {
            // Merge: load existing file (serde fills missing keys with defaults), write back
            let existing = Config::load()?;
            let path = Config::write_config_to_file(&existing, None)?;
            println!(
                "Config merged (new keys added with defaults): {}",
                path.display()
            );
        } else {
            let path = Config::write_defaults_to_file(None)?;
            if args.force {
                println!("Config overwritten with defaults: {}", path.display());
            } else {
                println!("Default config created: {}", path.display());
            }
        }
        return Ok(());
    }

    let config = Config::load()?;

    let show_status = args.status;
    let replay_service = args.replay_service;
    let recording_service = args.recording_service;
    let recording_geometry = args.recording_geometry.clone();
    let recording_monitor = args.recording_monitor.clone();
    let recording_output = args.recording_output.clone();
    let recording_mode = args.recording_mode;
    let settings = args.resolve(config);

    env_logger::Builder::from_default_env()
        .filter_level(settings.log.to_filter())
        .init();

    for problem in settings.keybinds.problems() {
        eprintln!("chomp: {}", problem);
    }

    log::info!("Starting chomp with settings: {:?}", settings);
    if replay_service {
        return replay::run_service(settings);
    }
    if recording_service {
        return capture::run_recording_service(
            settings,
            recording_mode.context("--recording-mode is required")?,
            recording_geometry,
            recording_monitor,
            recording_output.context("--recording-output is required")?,
        );
    }

    if let Some(action) = settings.replay_action {
        let saved = replay::control(&settings, action)?;
        if let Some(path) = saved {
            let notifier = ui::Notifier::new();
            notifier.send_info("Instant replay saved");
            handle_upload(&settings, &path, &notifier)?;
        }
        return Ok(());
    }

    if show_status {
        return handle_status(&settings);
    }

    if let Some(mode) = settings.request.mode {
        let notifier = ui::Notifier::new();

        if mode.is_video() && capture::recording(&settings)?.is_some() {
            return handle_stop_recording(&settings, &notifier, settings.request.to_clipboard());
        }

        apply_delay(&settings);

        if mode.is_video() {
            return handle_video_mode(
                &settings,
                &mode,
                &notifier,
                None,
                None,
                settings.request.to_clipboard(),
            );
        }

        // Area mode runs the selector anyway: take the image it cropped along with
        // the geometry, instead of capturing the region a second time.
        if mode == capture::CaptureMode::ImageArea {
            let selected = ui::App::run(settings.clone())?;
            if selected.cancelled() {
                return Ok(());
            }

            return handle_image_mode(
                &settings,
                &mode,
                &notifier,
                selected.image,
                selected.geometry,
                settings.request.to_clipboard(),
            );
        }

        return handle_image_mode(
            &settings,
            &mode,
            &notifier,
            None,
            None,
            settings.request.to_clipboard(),
        );
    }

    apply_delay(&settings);

    let selected = ui::App::run(settings.clone())?;
    if let Some(action) = selected.replay_action {
        let saved = replay::control(&settings, action)?;
        if let Some(path) = saved {
            let notifier = ui::Notifier::new();
            notifier.send_info("Instant replay saved");
            handle_upload(&settings, &path, &notifier)?;
        }
        return Ok(());
    }

    if let Some(mode) = selected.mode {
        let notifier = ui::Notifier::new();
        let to_clipboard = selected.to_clipboard || settings.request.to_clipboard();
        if mode == capture::CaptureMode::StopRecording {
            return handle_stop_recording(&settings, &notifier, to_clipboard);
        } else if mode.is_video() {
            return handle_video_mode(
                &settings,
                &mode,
                &notifier,
                selected.geometry,
                selected.target_monitor.as_deref(),
                to_clipboard,
            );
        } else {
            return handle_image_mode(
                &settings,
                &mode,
                &notifier,
                selected.image,
                selected.geometry,
                to_clipboard,
            );
        }
    }

    Ok(())
}

/// Applies delay if specified in settings.
fn apply_delay(settings: &Settings) {
    if let Some(delay_ms) = settings.delay {
        std::thread::sleep(std::time::Duration::from_millis(delay_ms));
    }
}

/// Uploads a file when upload configuration is present.
fn handle_upload(settings: &Settings, file_path: &Path, notifier: &ui::Notifier) -> Result<()> {
    if should_upload(settings) {
        if let Err(error) = upload_file(settings, file_path, notifier) {
            notifier.send_error("Upload failed", Some(&error.to_string()));
            return Err(error);
        }
    }
    Ok(())
}

/// Handles --status flag to show recording status.
fn handle_status(settings: &Settings) -> Result<()> {
    match capture::recording(settings)? {
        Some(status) => {
            let now_ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_millis() as u64)
                .unwrap_or(status.started_at_ms);
            let elapsed = now_ms.saturating_sub(status.started_at_ms) / 1000;
            println!("🔴 Recording in progress");
            println!("📁 Output: {}", status.output.display());
            println!(
                "⏱️ Elapsed: {:02}:{:02}:{:02}",
                elapsed / 3600,
                elapsed / 60 % 60,
                elapsed % 60
            );
            println!(
                "🎯 Mode: {} ({})",
                status.target.mode.as_str(),
                status.target.geometry
            );
            println!("Run chomp -m video-{} to stop", status.target.mode.as_str());
        }
        None => println!("⏹️ No recording active"),
    }

    Ok(())
}

/// Stops an in-progress recording and handles upload/notification.
fn handle_stop_recording(
    settings: &Settings,
    notifier: &ui::Notifier,
    to_clipboard: bool,
) -> Result<()> {
    let stopped = capture::stop_recording(settings)?;
    let output_file = stopped.output;
    println!("Recording saved to: {}", output_file.display());

    if stopped.clipboard || to_clipboard {
        if let Err(error) = system::copy_file(&settings.wl_copy, &output_file) {
            notifier.send_error("Clipboard copy failed", Some(&error.to_string()));
            return Err(error);
        }
        notifier.send_info("Screen recording copied to clipboard");
        return Ok(());
    }

    notifier.send_info("Screen recording saved");
    handle_upload(settings, &output_file, notifier)
}

/// Handles video recording modes.
fn handle_video_mode(
    settings: &Settings,
    mode: &capture::CaptureMode,
    notifier: &ui::Notifier,
    mut pre_geometry: Option<String>,
    target_monitor: Option<&str>,
    to_clipboard: bool,
) -> Result<()> {
    let recording_mode = match mode {
        capture::CaptureMode::VideoArea => capture::RecordingMode::Area,
        capture::CaptureMode::VideoWindow => capture::RecordingMode::Window,
        capture::CaptureMode::VideoScreen => capture::RecordingMode::Screen,
        _ => unreachable!(),
    };
    let (geometry, monitor): (Option<String>, Option<String>) = match mode {
        capture::CaptureMode::VideoArea => match pre_geometry.take() {
            Some(geo) => (Some(geo), None),
            None => {
                let selected = ui::App::run(settings.clone())?;
                let Some(geo) = selected.geometry else {
                    // Cancelled: nothing to record.
                    return Ok(());
                };
                (Some(geo), None)
            }
        },
        capture::CaptureMode::VideoWindow => {
            let geo = compositor::get_active_window()?;
            (Some(geo), None)
        }
        capture::CaptureMode::VideoScreen => {
            let mon = match target_monitor {
                Some(name) => name.to_string(),
                None => compositor::get_active_monitor()?,
            };
            (None, Some(mon))
        }
        _ => unreachable!(),
    };

    let output_file = generate_output_path(settings, "mp4")?;
    if output_file.as_os_str() == "-" {
        anyhow::bail!("stdout output is not supported for video recording");
    }

    capture::start_recording(
        settings,
        recording_mode,
        geometry.as_deref(),
        monitor.as_deref(),
        &output_file,
        to_clipboard,
    )?;

    let mode_name = recording_mode.as_str();

    notifier.send_info(&format!("Recording {}, run again to stop", mode_name));
    println!(
        "Recording started - run chomp -m video-{} to stop",
        mode_name
    );

    Ok(())
}

/// Handles image capture modes.
fn handle_image_mode(
    settings: &Settings,
    mode: &capture::CaptureMode,
    notifier: &ui::Notifier,
    pre_captured: Option<capture::CapturedImage>,
    pre_geometry: Option<String>,
    to_clipboard: bool,
) -> Result<()> {
    let output_file = generate_output_path(settings, "png")?;

    if output_file.as_os_str() == "-" {
        anyhow::ensure!(
            !settings.annotate,
            "Annotation is not supported with stdout output"
        );
        let png = capture_as_png(
            settings,
            mode,
            pre_captured.as_ref(),
            pre_geometry.as_deref(),
        )?;
        std::io::stdout()
            .lock()
            .write_all(&png)
            .context("Failed to write image to stdout")?;
        return Ok(());
    }

    if settings.annotate {
        let png = capture_as_png(
            settings,
            mode,
            pre_captured.as_ref(),
            pre_geometry.as_deref(),
        )?;
        if let Err(error) = system::annotate(&settings.satty_path, &png, &output_file) {
            notifier.send_error("Annotation failed", Some(&error.to_string()));
            return Err(error);
        }
        // satty creates output only after a save action.
        if !output_file.exists() {
            return Ok(());
        }
        if to_clipboard {
            return copy_to_clipboard(settings, notifier, &output_file);
        }
    } else if let Some(img) = pre_captured {
        capture::save_captured_image(img, &output_file)?;
    } else {
        let rect = image_capture_rect(settings, mode, pre_geometry.as_deref())?;
        capture::capture_screenshot(rect, &output_file)?;
    }

    log::info!("Screenshot saved to {}", output_file.display());

    if to_clipboard {
        return copy_to_clipboard(settings, notifier, &output_file);
    }

    if should_upload(settings) {
        if let Err(error) = upload_file(settings, &output_file, notifier) {
            if let Err(clipboard_error) = system::copy_image(&settings.wl_copy, &output_file) {
                notifier.send_error(
                    "Upload and clipboard copy failed",
                    Some(&clipboard_error.to_string()),
                );
            } else {
                notifier.send_info("Upload failed - image copied to clipboard");
            }
            return Err(error);
        }
    } else {
        notifier.send_info(&format!("Screenshot saved: {}", output_file.display()));
        println!("Screenshot saved: {}", output_file.display());
    }

    Ok(())
}

/// Copies a saved screenshot to the clipboard and notifies the user.
fn copy_to_clipboard(
    settings: &Settings,
    notifier: &ui::Notifier,
    output_file: &Path,
) -> Result<()> {
    if let Err(error) = system::copy_image(&settings.wl_copy, output_file) {
        notifier.send_error("Clipboard copy failed", Some(&error.to_string()));
        return Err(error);
    }

    notifier.send_info("Screenshot copied to clipboard");
    println!("Screenshot copied to clipboard: {}", output_file.display());
    Ok(())
}

/// Returns the capture as PNG bytes, from the image the selector already took
/// when there is one, otherwise by capturing the region now.
fn capture_as_png(
    settings: &Settings,
    mode: &capture::CaptureMode,
    pre_captured: Option<&capture::CapturedImage>,
    pre_geometry: Option<&str>,
) -> Result<Vec<u8>> {
    match pre_captured {
        Some(img) => capture::captured_image_to_png(img),
        None => {
            let rect = image_capture_rect(settings, mode, pre_geometry)?;
            capture::capture_png_bytes(rect)
        }
    }
}

/// Computes the capture rectangle for a non-video, non-pre-captured image mode.
fn image_capture_rect(
    settings: &Settings,
    mode: &capture::CaptureMode,
    pre_geometry: Option<&str>,
) -> Result<render::Rect> {
    match mode {
        capture::CaptureMode::ImageArea => {
            if let Some(geo) = pre_geometry {
                return render::Rect::from_geometry_string(geo);
            }
            let selected = ui::App::run(settings.clone())?;
            let geometry = selected.geometry.context("Selection produced no region")?;
            render::Rect::from_geometry_string(&geometry)
        }
        capture::CaptureMode::ImageWindow => {
            let geometry_str = compositor::get_active_window()?;
            render::Rect::from_geometry_string(&geometry_str)
        }
        capture::CaptureMode::ImageScreen => {
            if let Some(geo) = pre_geometry {
                render::Rect::from_geometry_string(geo)
            } else {
                active_monitor_rect()
            }
        }
        _ => unreachable!(),
    }
}

/// Returns the global rectangle of the active monitor, falling back to the first output.
fn active_monitor_rect() -> Result<render::Rect> {
    let conn =
        wayland_client::Connection::connect_to_env().context("Failed to connect to Wayland")?;
    let outputs = compositor::get_outputs(&conn)?;

    match compositor::get_active_monitor() {
        Ok(name) => outputs
            .iter()
            .find(|output| output.name == name)
            .map(|output| output.logical)
            .with_context(|| format!("Active monitor '{}' not found among outputs", name)),
        Err(error) => {
            log::warn!(
                "Failed to query active monitor: {}. Using first output.",
                error
            );
            Ok(outputs[0].logical)
        }
    }
}

/// Generates output file path, preferring an explicit --output over a timestamped name.
///
/// Creates the directory the capture will be written to, so a save path that does
/// not exist yet fails here rather than after the capture is already taken.
pub(crate) fn generate_output_path(settings: &Settings, extension: &str) -> Result<PathBuf> {
    let path = match &settings.output {
        Some(output) => {
            anyhow::ensure!(
                output.as_os_str() == "-" || output.extension().is_some_and(|ext| ext == extension),
                "Output file must use the .{} extension",
                extension
            );
            output.clone()
        }
        None => unique_output_path(&settings.save_path, extension)?,
    };

    if path.as_os_str() != "-" {
        if let Some(dir) = path.parent().filter(|dir| !dir.exists()) {
            std::fs::create_dir_all(dir)
                .with_context(|| format!("Failed to create output directory {}", dir.display()))?;
        }
    }

    Ok(path)
}

pub(crate) fn unique_output_path(directory: &Path, extension: &str) -> Result<PathBuf> {
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    static SEQUENCE: AtomicU64 = AtomicU64::new(0);

    std::fs::create_dir_all(directory)
        .with_context(|| format!("Failed to create output directory {}", directory.display()))?;

    for _ in 0..1000 {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .context("System clock is before the Unix epoch")?
            .as_nanos();
        let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let path = directory.join(format!(
            "{}-{}-{}.{}",
            nanos,
            std::process::id(),
            sequence,
            extension
        ));
        if !path.exists() {
            return Ok(path);
        }
    }

    anyhow::bail!("Could not allocate a unique output filename")
}

/// Checks if upload is enabled and configured.
fn should_upload(settings: &Settings) -> bool {
    settings.upload
        && !settings.zipline_url.is_empty()
        && !settings.zipline_token.as_os_str().is_empty()
}

/// Uploads file to Zipline.
fn upload_file(settings: &Settings, file_path: &Path, notifier: &ui::Notifier) -> Result<String> {
    let (url, service_name) = upload::upload_to_zipline(
        &settings.zipline_url,
        &settings.zipline_token,
        settings.original_name,
        file_path,
    )?;

    // Upload succeeded - try to copy URL to clipboard
    let clipboard_failed = if let Err(e) = system::copy_text(&settings.wl_copy, &url) {
        log::warn!("Failed to copy URL to clipboard: {}", e);
        true
    } else {
        false
    };

    // Show notification with URL action button
    let message = if clipboard_failed {
        "Upload successful (clipboard copy failed)"
    } else {
        "Upload successful"
    };
    notifier.send_with_action(service_name, message, &url);

    println!("Uploaded: {}", url);

    Ok(url)
}

#[cfg(test)]
#[path = "main_test.rs"]
mod tests;
