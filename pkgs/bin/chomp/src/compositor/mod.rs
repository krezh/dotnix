//! Compositor integration domain

pub mod backend;
pub mod protocol;

pub use protocol::{Screencopy, get_outputs};

use anyhow::Result;
use std::path::Path;

use crate::config::ReplayConfig;

/// How a toplevel capture protocol names a window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaptureHandle {
    /// The low half of the window's address, for hyprland-toplevel-export.
    Hyprland(u32),
    /// The ext-foreign-toplevel identifier, for ext-image-copy-capture.
    Foreign(String),
}

/// A window instant replay may follow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaggedWindow {
    /// The compositor's own name for the window, only compared and shown.
    pub address: String,
    pub capture_handle: CaptureHandle,
    pub class: String,
    pub title: String,
    /// 0 for the focused window, higher the longer ago it had focus, and
    /// negative when it never had focus.
    pub focus_history_id: i64,
}

/// The windows instant replay may follow under `compositor`.
pub fn replay_windows(compositor: Compositor, replay: &ReplayConfig) -> Result<Vec<TaggedWindow>> {
    check_replay(compositor, replay)?;
    match compositor {
        Compositor::Hyprland => backend::hyprland::get_tagged_windows(
            replay.hyprland_tag.as_deref().unwrap_or_default(),
        ),
        Compositor::Umbriel => backend::umbriel::get_matching_windows(&replay.umbriel_app_ids),
        Compositor::Niri | Compositor::Unknown => Ok(Vec::new()),
    }
}

/// Fails when instant replay cannot run under `compositor`, or `replay`
/// names no windows for it.
pub fn check_replay(compositor: Compositor, replay: &ReplayConfig) -> Result<()> {
    match compositor {
        Compositor::Hyprland => anyhow::ensure!(
            replay
                .hyprland_tag
                .as_ref()
                .is_some_and(|tag| !tag.trim().is_empty()),
            "capture.replay.hyprland_tag is required for instant replay under Hyprland"
        ),
        Compositor::Umbriel => anyhow::ensure!(
            !replay.umbriel_app_ids.is_empty(),
            "capture.replay.umbriel_app_ids is required for instant replay under umbriel"
        ),
        Compositor::Niri | Compositor::Unknown => {
            anyhow::bail!("Instant replay is unavailable under {}", compositor.name())
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Compositor {
    Hyprland,
    Niri,
    Umbriel,
    Unknown,
}

impl Compositor {
    pub fn name(self) -> &'static str {
        match self {
            Self::Hyprland => "Hyprland",
            Self::Niri => "Niri",
            Self::Umbriel => "Umbriel",
            Self::Unknown => "Unknown",
        }
    }
    pub fn supports_window_capture(self) -> bool {
        matches!(self, Self::Hyprland | Self::Niri | Self::Umbriel)
    }
}

pub fn detect_compositor() -> Compositor {
    if hyprland_socket_exists() {
        Compositor::Hyprland
    } else if env_socket_exists("NIRI_SOCKET") {
        Compositor::Niri
    } else if backend::umbriel::socket().is_some_and(|path| path.exists()) {
        Compositor::Umbriel
    } else {
        Compositor::Unknown
    }
}

pub fn get_active_window() -> Result<String> {
    match detect_compositor() {
        Compositor::Hyprland => backend::hyprland::get_active_window(),
        Compositor::Niri => backend::niri::get_active_window(),
        Compositor::Umbriel => backend::umbriel::get_active_window(),
        Compositor::Unknown => {
            anyhow::bail!("Active-window capture is unavailable for the current compositor")
        }
    }
}

pub fn get_active_monitor() -> Result<String> {
    match detect_compositor() {
        Compositor::Hyprland => backend::hyprland::get_active_monitor(),
        Compositor::Niri => backend::niri::get_active_monitor(),
        Compositor::Umbriel => backend::umbriel::get_active_monitor(),
        Compositor::Unknown => {
            anyhow::bail!("Active-output detection is unavailable for the current compositor")
        }
    }
}

pub fn get_cursor_monitor() -> Result<String> {
    match detect_compositor() {
        Compositor::Hyprland => backend::hyprland::get_cursor_monitor(),
        Compositor::Umbriel => backend::umbriel::get_active_monitor(),
        Compositor::Niri | Compositor::Unknown => {
            anyhow::bail!("Cursor-monitor detection is unavailable for the current compositor")
        }
    }
}

fn env_socket_exists(variable: &str) -> bool {
    std::env::var_os(variable).is_some_and(|path| Path::new(&path).exists())
}

fn hyprland_socket_exists() -> bool {
    let (Some(runtime), Some(signature)) = (
        std::env::var_os("XDG_RUNTIME_DIR"),
        std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE"),
    ) else {
        return false;
    };
    Path::new(&runtime)
        .join("hypr")
        .join(signature)
        .join(".socket.sock")
        .exists()
}
