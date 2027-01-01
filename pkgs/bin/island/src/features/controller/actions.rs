//! One-shot active HID commands for the 2026 Steam Controller (haptic ping and power off).

use std::{
    fs::OpenOptions,
    io::{self, Write},
    os::unix::{fs::OpenOptionsExt, io::AsRawFd},
    path::{Path, PathBuf},
};

use super::{
    read::{open_hidraw_by_others, scan_hidraw},
    state::{Device, SCRIPT_PING, SIDE_TRACKPAD_BOTH, haptic_script_report, power_off_report},
};

/// Linux `HIDIOCSFEATURE(64)`: `_IOWR('H', 0x06, 64)`.
const HIDIOCSFEATURE_64: libc::Ioctl = (3 << 30) | (64 << 16) | ((b'H' as libc::Ioctl) << 8) | 0x06;

fn targets(devices: &[Device]) -> Vec<PathBuf> {
    let known: Vec<PathBuf> = devices
        .iter()
        .filter_map(|device| device.dev_path.clone())
        .collect();
    if !known.is_empty() {
        return known;
    }

    // Fall back to hidraw candidates when the controller came from sysfs or hasn't been sampled yet.
    let scan = scan_hidraw();
    let held = open_hidraw_by_others();
    let held_candidates: Vec<PathBuf> = scan
        .candidates
        .iter()
        .filter(|candidate| held.contains(&candidate.dev_path))
        .map(|candidate| candidate.dev_path.clone())
        .collect();
    if !held_candidates.is_empty() {
        return held_candidates;
    }
    scan.candidates
        .into_iter()
        .map(|candidate| candidate.dev_path)
        .collect()
}

fn write_output(path: &Path, report: &[u8]) -> io::Result<()> {
    let mut file = OpenOptions::new()
        .write(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(path)?;
    file.write_all(report)
}

fn send_feature(path: &Path, mut report: [u8; 64]) -> io::Result<()> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(path)?;
    // `HIDIOCSFEATURE_64` reads/writes at most 64 bytes at `report.as_mut_ptr()`.
    #[expect(unsafe_code)]
    let rc = unsafe { libc::ioctl(file.as_raw_fd(), HIDIOCSFEATURE_64, report.as_mut_ptr()) };
    if rc < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Plays the Identify Controller haptic ping (`0x85` `PHONE_RINGING_1`) on connected controller(s).
pub fn ping(devices: &[Device]) -> Result<(), String> {
    let paths = targets(devices);
    if paths.is_empty() {
        return Err("no Steam Controller found".to_owned());
    }
    let report = haptic_script_report(SIDE_TRACKPAD_BOTH, SCRIPT_PING, 0);
    let mut sent = false;
    let mut last_err = None;
    for path in paths {
        match write_output(&path, &report) {
            Ok(()) => sent = true,
            Err(error) => last_err = Some(error),
        }
    }
    if sent {
        Ok(())
    } else {
        Err(format!(
            "cannot ping Steam Controller: {}",
            last_err.map_or_else(|| "write failed".to_owned(), |e| e.to_string())
        ))
    }
}

/// Commands connected controller(s) to power off (`0x9F` `"off!"`).
pub fn power_off(devices: &[Device]) -> Result<(), String> {
    let paths = targets(devices);
    if paths.is_empty() {
        return Err("no Steam Controller found".to_owned());
    }
    let report = power_off_report();
    let mut sent = false;
    let mut last_err = None;
    for path in paths {
        match send_feature(&path, report) {
            Ok(()) => sent = true,
            Err(error) => last_err = Some(error),
        }
    }
    if sent {
        Ok(())
    } else {
        Err(format!(
            "cannot power off Steam Controller: {}",
            last_err.map_or_else(|| "ioctl failed".to_owned(), |e| e.to_string())
        ))
    }
}
