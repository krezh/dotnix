//! Reads Steam Controller telemetry from `hid-steam` power supplies when available, falling back
//! to passive `O_RDONLY` `hidraw` sampling when Steam or another client already owns the device.

use std::{
    collections::{HashMap, HashSet},
    env,
    fs::{self, File, OpenOptions},
    io::{ErrorKind, Read, Seek, SeekFrom},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use rustix::event::{PollFd, PollFlags};
use tracing::debug;

use super::state::{
    ChargeState, Device, HidInfo, PuckInfo, REPORT_INPUT, RawBattery, Reading, Snapshot,
    SteamLogInfo, Transport, estimate_time, parse_battery_report, parse_hid_uevent,
    parse_power_supply_dir, parse_steam_controller_log, parse_wireless_report,
};
use crate::time::poll_until;

const SUPPLIES: &str = "/sys/class/power_supply";
const HIDRAW: &str = "/sys/class/hidraw";
/// Battery status (`0x43`) arrives roughly every 3.5 s; leave comfortable margin to catch one.
const SAMPLE_WINDOW: Duration = Duration::from_millis(5000);
/// Wait at least this long before exiting early so other awake slots on the Puck can announce.
const MULTI_SLOT_GRACE: Duration = Duration::from_millis(600);
/// Bytes read from the tail of Steam's controller UI log.
const STEAM_LOG_TAIL: u64 = 16_384;

/// Tracks per-controller level baselines across polls so discharge/charge ETA can be estimated.
#[derive(Default)]
pub struct Tracker {
    baselines: HashMap<String, (ChargeState, Instant, u8)>,
}

impl Tracker {
    fn update_etas(&mut self, devices: &mut [Device]) {
        let now = Instant::now();
        let active_ids: HashSet<String> = devices.iter().map(|d| d.id.clone()).collect();
        self.baselines.retain(|id, _| active_ids.contains(id));

        for device in devices {
            let baseline = match self.baselines.get(&device.id).copied() {
                Some((state, started, start_level)) if state == device.charge => {
                    Some((now.saturating_duration_since(started), start_level))
                }
                _ => {
                    self.baselines
                        .insert(device.id.clone(), (device.charge, now, device.level));
                    None
                }
            };
            device.eta = estimate_time(
                device.charge,
                device.level,
                device.voltage_mv,
                device.current_ma,
                baseline,
            );
        }
    }
}

pub fn read(tracker: &mut Tracker) -> Reading {
    let scan = scan_hidraw();
    let steam_log = read_steam_log();
    let mut devices = read_power_supplies(Path::new(SUPPLIES));

    if devices.is_empty() {
        match read_hidraw(&scan.candidates) {
            Ok(found) => devices = found,
            Err(error) => return Reading::Failed(error),
        }
    }

    if devices.is_empty() {
        tracker.baselines.clear();
        return match scan.puck {
            Some(puck) => Reading::Present(Snapshot {
                devices: Vec::new(),
                puck: Some(puck),
            }),
            None => Reading::Absent,
        };
    }

    // Fill serial and active Steam Input layout from Steam's log when hidraw lacks them.
    if devices.len() == 1 {
        let device = &mut devices[0];
        if device.serial.is_none() {
            device.serial = steam_log.serial;
        }
        device.layout = steam_log.layout;
    } else if let Some(layout) = steam_log.layout {
        for device in &mut devices {
            device.layout = Some(layout.clone());
        }
    }

    devices.sort_by(|a, b| a.transport.cmp(&b.transport).then_with(|| a.id.cmp(&b.id)));
    tracker.update_etas(&mut devices);

    let puck = scan.puck.map(|mut puck| {
        puck.active_slots = devices
            .iter()
            .filter(|device| matches!(device.transport, Transport::Puck { .. }))
            .count() as u8;
        puck
    });

    Reading::Present(Snapshot { devices, puck })
}

fn read_power_supplies(root: &Path) -> Vec<Device> {
    let Ok(entries) = fs::read_dir(root) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| parse_power_supply_dir(&entry.path()))
        .collect()
}

fn read_steam_log() -> SteamLogInfo {
    let Some(home) = env::var_os("HOME") else {
        return SteamLogInfo::default();
    };
    let path = PathBuf::from(home).join(".local/share/Steam/logs/controller_ui.txt");
    let Ok(mut file) = File::open(path) else {
        return SteamLogInfo::default();
    };
    let Ok(len) = file.metadata().map(|meta| meta.len()) else {
        return SteamLogInfo::default();
    };
    let start = len.saturating_sub(STEAM_LOG_TAIL);
    if file.seek(SeekFrom::Start(start)).is_err() {
        return SteamLogInfo::default();
    }
    let mut bytes = Vec::new();
    if file.read_to_end(&mut bytes).is_err() {
        return SteamLogInfo::default();
    }
    parse_steam_controller_log(&String::from_utf8_lossy(&bytes))
}

pub struct Candidate {
    pub dev_path: PathBuf,
    pub info: HidInfo,
}

pub struct HidrawScan {
    pub candidates: Vec<Candidate>,
    pub puck: Option<PuckInfo>,
}

pub fn scan_hidraw() -> HidrawScan {
    let Ok(entries) = fs::read_dir(HIDRAW) else {
        return HidrawScan {
            candidates: Vec::new(),
            puck: None,
        };
    };
    let mut candidates = Vec::new();
    let mut puck_serial = None;
    let mut puck_slots = 0u8;
    let mut saw_puck = false;

    for entry in entries.flatten() {
        let dir = entry.path();
        let Ok(uevent) = fs::read_to_string(dir.join("device/uevent")) else {
            continue;
        };
        let Some(info) = parse_hid_uevent(&uevent) else {
            continue;
        };
        if matches!(info.transport, Transport::Puck { .. }) {
            saw_puck = true;
            if info.is_dongle_control {
                puck_serial = info.serial;
                continue;
            }
            puck_slots = puck_slots.saturating_add(1);
        }
        let Some(name) = dir.file_name() else {
            continue;
        };
        candidates.push(Candidate {
            dev_path: Path::new("/dev").join(name),
            info,
        });
    }
    candidates.sort_by(|a, b| {
        a.info
            .transport
            .cmp(&b.info.transport)
            .then_with(|| a.dev_path.cmp(&b.dev_path))
    });
    let puck = saw_puck.then_some(PuckInfo {
        serial: puck_serial,
        active_slots: 0,
        total_slots: puck_slots.max(4),
    });
    HidrawScan { candidates, puck }
}

/// Returns `/dev/hidraw*` paths already held open by another process of this user (such as Steam).
///
/// Opening a `hid-steam`-managed `hidraw` node increments `client_opened` and causes the kernel
/// driver to tear down its gamepad input device. Restricting passive reads to nodes another
/// client already opened avoids disturbing non-Steam kernel input.
pub fn open_hidraw_by_others() -> HashSet<PathBuf> {
    let self_pid = std::process::id();
    let mut open = HashSet::new();
    let Ok(procs) = fs::read_dir("/proc") else {
        return open;
    };
    for entry in procs.flatten() {
        let Ok(pid) = entry.file_name().to_string_lossy().parse::<u32>() else {
            continue;
        };
        if pid == self_pid {
            continue;
        }
        let Ok(fds) = fs::read_dir(entry.path().join("fd")) else {
            continue;
        };
        for fd in fds.flatten() {
            if let Ok(target) = fs::read_link(fd.path())
                && is_hidraw_path(&target)
            {
                open.insert(target);
            }
        }
    }
    open
}

fn is_hidraw_path(path: &Path) -> bool {
    path.parent() == Some(Path::new("/dev"))
        && path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with("hidraw"))
}

struct Slot {
    dev_path: PathBuf,
    file: File,
    info: HidInfo,
    active: bool,
    battery: Option<RawBattery>,
    rssi_dbm: Option<i8>,
    input_count: u32,
    first_input: Option<Instant>,
    last_input: Option<Instant>,
}

impl Slot {
    fn complete(&self) -> bool {
        let Some(_) = self.battery else {
            return false;
        };
        match self.info.transport {
            Transport::Puck { .. } => self.rssi_dbm.is_some(),
            _ => true,
        }
    }

    fn poll_hz(&self) -> Option<u16> {
        if self.input_count < 10 {
            return None;
        }
        let elapsed = self.last_input?.saturating_duration_since(self.first_input?);
        if elapsed < Duration::from_millis(50) {
            return None;
        }
        let hz = (f64::from(self.input_count - 1) / elapsed.as_secs_f64()).round();
        (hz.is_finite() && hz >= 1.0 && hz <= f64::from(u16::MAX)).then_some(hz as u16)
    }

    fn into_device(self) -> Option<Device> {
        let poll_hz = self.poll_hz();
        let battery = self.battery?;
        let id = match (&self.info.serial, self.info.transport) {
            (Some(serial), _) => serial.clone(),
            (None, Transport::Puck { slot: Some(slot) }) => format!("puck-slot-{slot}"),
            (None, Transport::Puck { slot: None }) => "puck".to_owned(),
            (None, Transport::Wired) => "wired".to_owned(),
            (None, Transport::Bluetooth) => "bluetooth".to_owned(),
            (None, Transport::Unknown) => "steam".to_owned(),
        };
        Some(Device {
            id,
            serial: self.info.serial,
            dev_path: Some(self.dev_path),
            level: battery.level,
            charge: battery.charge,
            transport: self.info.transport,
            voltage_mv: (battery.battery_voltage_mv > 0).then_some(battery.battery_voltage_mv),
            system_voltage_mv: (battery.system_voltage_mv > 0)
                .then_some(battery.system_voltage_mv),
            input_voltage_mv: (battery.input_voltage_mv > 0).then_some(battery.input_voltage_mv),
            current_ma: Some(battery.battery_current_ma),
            input_current_ma: Some(battery.input_current_ma),
            temp_mc: (battery.temp_mc != 0).then_some(battery.temp_mc),
            rssi_dbm: self.rssi_dbm,
            poll_hz,
            layout: None,
            eta: None,
        })
    }
}

fn read_hidraw(candidates: &[Candidate]) -> Result<Vec<Device>, String> {
    if candidates.is_empty() {
        return Ok(Vec::new());
    }

    let held_by_others = candidates
        .iter()
        .any(|c| c.info.driver.as_deref() == Some("hid-steam"))
        .then(open_hidraw_by_others);

    let mut slots = Vec::new();
    for candidate in candidates {
        if candidate.info.driver.as_deref() == Some("hid-steam")
            && !held_by_others
                .as_ref()
                .is_some_and(|held| held.contains(&candidate.dev_path))
        {
            continue;
        }
        match OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NONBLOCK | libc::O_CLOEXEC)
            .open(&candidate.dev_path)
        {
            Ok(file) => slots.push(Slot {
                dev_path: candidate.dev_path.clone(),
                file,
                info: candidate.info.clone(),
                active: false,
                battery: None,
                rssi_dbm: None,
                input_count: 0,
                first_input: None,
                last_input: None,
            }),
            Err(error) => debug!(
                path = %candidate.dev_path.display(),
                "cannot open controller hidraw: {error}"
            ),
        }
    }

    if slots.is_empty() {
        return Ok(Vec::new());
    }

    let start = Instant::now();
    let deadline = start + SAMPLE_WINDOW;
    let mut buf = [0u8; 128];

    while Instant::now() < deadline {
        let ready = {
            let mut poll_fds: Vec<PollFd<'_>> = slots
                .iter()
                .map(|slot| PollFd::new(&slot.file, PollFlags::IN))
                .collect();
            match poll_until(&mut poll_fds, deadline) {
                Ok(0) => break,
                Ok(_) => poll_fds
                    .iter()
                    .map(|fd| fd.revents().contains(PollFlags::IN))
                    .collect::<Vec<_>>(),
                Err(error) => return Err(format!("cannot poll controller hidraw: {error}")),
            }
        };

        let now = Instant::now();
        for (slot, readable) in slots.iter_mut().zip(ready) {
            if !readable {
                continue;
            }
            loop {
                match slot.file.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        slot.active = true;
                        let packet = &buf[..n];
                        if packet[0] == REPORT_INPUT {
                            slot.input_count = slot.input_count.saturating_add(1);
                            slot.first_input.get_or_insert(now);
                            slot.last_input = Some(now);
                        } else if let Some(battery) = parse_battery_report(packet) {
                            slot.battery = Some(battery);
                        } else if let Some(rssi) = parse_wireless_report(packet) {
                            slot.rssi_dbm = Some(rssi);
                        }
                    }
                    Err(error) if error.kind() == ErrorKind::WouldBlock => break,
                    Err(_) => break,
                }
            }
        }

        let any_battery = slots.iter().any(|slot| slot.battery.is_some());
        let all_active_complete = slots
            .iter()
            .filter(|slot| slot.active)
            .all(Slot::complete);
        if start.elapsed() >= MULTI_SLOT_GRACE && any_battery && all_active_complete {
            break;
        }
    }

    Ok(slots.into_iter().filter_map(Slot::into_device).collect())
}

#[cfg(test)]
#[path = "read_test.rs"]
mod tests;
