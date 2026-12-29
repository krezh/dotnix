//! Steam Controller telemetry, ETA estimates, Steam log parsing, and HID action report builders.

use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

pub const REPORT_BATTERY: u8 = 0x43;
pub const REPORT_INPUT: u8 = 0x42;
pub const REPORT_WIRELESS: u8 = 0x7b;
pub const REPORT_FEATURES_CONTROLLER: u8 = 0x01;
pub const REPORT_HAPTIC_SCRIPT: u8 = 0x85;

pub const OP_TURN_OFF_CONTROLLER: u8 = 0x9f;

/// Trackpad actuators (both sides) for `0x85` haptic script reports.
pub const SIDE_TRACKPAD_BOTH: u8 = 2;
/// Official Identify Controller "Ping" haptic script (`PHONE_RINGING_1`).
pub const SCRIPT_PING: u8 = 0x0c;

/// Input voltage above this on a Puck-connected controller means it is seated on the magnetic dock.
pub const DOCK_VOLTAGE_MV: u16 = 4000;
/// Rated Triton Lithium-ion pack capacity in watt-hours.
pub const PACK_CAPACITY_WH: f32 = 8.39;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChargeState {
    Discharging,
    Charging,
    Full,
    Unknown,
}

impl ChargeState {
    pub fn from_triton(raw: u8) -> Self {
        match raw {
            1 => Self::Discharging,
            2 => Self::Charging,
            4 => Self::Full,
            _ => Self::Unknown,
        }
    }

    pub fn from_sysfs(status: &str) -> Self {
        match status {
            "Discharging" => Self::Discharging,
            "Charging" => Self::Charging,
            "Full" | "Not charging" => Self::Full,
            _ => Self::Unknown,
        }
    }

    pub fn charging(self) -> bool {
        matches!(self, Self::Charging | Self::Full)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Transport {
    Puck { slot: Option<u8> },
    Wired,
    Bluetooth,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Estimate {
    /// Approximate seconds remaining until empty.
    Remaining(u64),
    /// Approximate seconds until full.
    ToFull(u64),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawBattery {
    pub charge: ChargeState,
    pub level: u8,
    pub battery_voltage_mv: u16,
    pub system_voltage_mv: u16,
    pub input_voltage_mv: u16,
    pub battery_current_ma: i16,
    pub input_current_ma: i16,
    /// Milli-degrees Celsius (e.g. `25592` = 25.59°C).
    pub temp_mc: i16,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PuckInfo {
    pub serial: Option<String>,
    pub active_slots: u8,
    pub total_slots: u8,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SteamLogInfo {
    pub serial: Option<String>,
    pub layout: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub id: String,
    pub serial: Option<String>,
    pub dev_path: Option<PathBuf>,
    pub level: u8,
    pub charge: ChargeState,
    pub transport: Transport,
    pub voltage_mv: Option<u16>,
    pub system_voltage_mv: Option<u16>,
    pub input_voltage_mv: Option<u16>,
    pub current_ma: Option<i16>,
    pub input_current_ma: Option<i16>,
    /// Milli-degrees Celsius.
    pub temp_mc: Option<i16>,
    pub rssi_dbm: Option<i8>,
    pub poll_hz: Option<u16>,
    pub layout: Option<String>,
    pub eta: Option<Estimate>,
}

impl Device {
    pub fn docked(&self) -> bool {
        matches!(self.transport, Transport::Puck { .. })
            && self
                .input_voltage_mv
                .is_some_and(|voltage| voltage >= DOCK_VOLTAGE_MV)
    }

    pub fn connection_label(&self) -> String {
        match self.transport {
            Transport::Puck { slot } => {
                let mode = if self.docked() { "Docked" } else { "Wireless" };
                match slot {
                    Some(slot) if slot > 1 => format!("{mode} · Puck slot {slot}"),
                    _ => format!("{mode} · Puck"),
                }
            }
            Transport::Wired => "Wired · USB".to_owned(),
            Transport::Bluetooth => "Bluetooth".to_owned(),
            Transport::Unknown => "Connected".to_owned(),
        }
    }

    /// Display name when `total` controllers are connected.
    pub fn display_name(&self, total: usize) -> String {
        if total <= 1 {
            return "Steam Controller".to_owned();
        }
        match (&self.serial, self.transport) {
            (_, Transport::Puck { slot: Some(slot) }) => format!("Steam Controller · Slot {slot}"),
            (Some(serial), _) => format!("Steam Controller ({serial})"),
            (None, Transport::Wired) => "Steam Controller · Wired".to_owned(),
            (None, Transport::Bluetooth) => "Steam Controller · Bluetooth".to_owned(),
            (None, _) => "Steam Controller".to_owned(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub devices: Vec<Device>,
    pub puck: Option<PuckInfo>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Reading {
    #[default]
    Absent,
    Present(Snapshot),
    Failed(String),
}

impl Reading {
    pub fn devices(&self) -> &[Device] {
        match self {
            Self::Present(snapshot) => &snapshot.devices,
            _ => &[],
        }
    }

    pub fn snapshot(&self) -> Option<&Snapshot> {
        match self {
            Self::Present(snapshot) => Some(snapshot),
            _ => None,
        }
    }
}

/// Decodes Triton `ID_TRITON_BATTERY_STATUS` (report `0x43`, 15 bytes).
pub fn parse_battery_report(packet: &[u8]) -> Option<RawBattery> {
    if packet.len() < 15 || packet[0] != REPORT_BATTERY {
        return None;
    }
    let u16_at = |offset| u16::from_le_bytes([packet[offset], packet[offset + 1]]);
    let i16_at = |offset| i16::from_le_bytes([packet[offset], packet[offset + 1]]);
    Some(RawBattery {
        charge: ChargeState::from_triton(packet[1]),
        level: packet[2].min(100),
        battery_voltage_mv: u16_at(3),
        system_voltage_mv: u16_at(5),
        input_voltage_mv: u16_at(7),
        battery_current_ma: i16_at(9),
        input_current_ma: i16_at(11),
        temp_mc: i16_at(13),
    })
}

/// Decodes periodic wireless link telemetry (report `0x7B`, >= 10 bytes), returning RSSI in dBm.
pub fn parse_wireless_report(packet: &[u8]) -> Option<i8> {
    if packet.len() < 10 || packet[0] != REPORT_WIRELESS {
        return None;
    }
    Some(packet[9] as i8)
}

/// Builds a 4-byte HID output report for `ID_OUT_REPORT_HAPTIC_SCRIPT` (`0x85`).
pub fn haptic_script_report(side: u8, script_id: u8, gain_db: i8) -> [u8; 4] {
    [REPORT_HAPTIC_SCRIPT, side, script_id, gain_db as u8]
}

/// Builds a 64-byte `HIDIOCSFEATURE` payload for `ID_TURN_OFF_CONTROLLER` (`0x9F`, `"off!"`).
pub fn power_off_report() -> [u8; 64] {
    let mut report = [0u8; 64];
    report[0] = REPORT_FEATURES_CONTROLLER;
    report[1] = OP_TURN_OFF_CONTROLLER;
    report[2] = 4;
    report[3..7].copy_from_slice(b"off!");
    report
}

/// Estimates time remaining or time to full from live charging power or observed level change.
pub fn estimate_time(
    charge: ChargeState,
    level: u8,
    voltage_mv: Option<u16>,
    current_ma: Option<i16>,
    baseline: Option<(Duration, u8)>,
) -> Option<Estimate> {
    if charge == ChargeState::Charging
        && level < 100
        && let (Some(mv), Some(ma)) = (voltage_mv, current_ma)
        && ma > 20
    {
        let watts = (f32::from(mv) * f32::from(ma)) / 1_000_000.0;
        if watts > 0.05 {
            let remaining_wh = PACK_CAPACITY_WH * f32::from(100 - level) / 100.0;
            let secs = (remaining_wh / watts * 3600.0).round() as u64;
            if secs > 0 {
                return Some(Estimate::ToFull(secs));
            }
        }
    }

    let (elapsed, start_level) = baseline?;
    if elapsed < Duration::from_secs(300) {
        return None;
    }
    let elapsed_secs = elapsed.as_secs();
    match charge {
        ChargeState::Discharging if start_level > level && start_level - level >= 2 => {
            let drop = u64::from(start_level - level);
            let secs = elapsed_secs.saturating_mul(u64::from(level)) / drop;
            (secs > 0).then_some(Estimate::Remaining(secs))
        }
        ChargeState::Charging if level > start_level && level < 100 && level - start_level >= 2 => {
            let gain = u64::from(level - start_level);
            let secs = elapsed_secs.saturating_mul(u64::from(100 - level)) / gain;
            (secs > 0).then_some(Estimate::ToFull(secs))
        }
        _ => None,
    }
}

/// Extracts the latest wireless Triton serial and active Steam Input layout from Steam's UI log.
pub fn parse_steam_controller_log(text: &str) -> SteamLogInfo {
    let mut info = SteamLogInfo::default();
    let mut in_triton_attrs = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.contains("attributes (wireless):") {
            in_triton_attrs = true;
            continue;
        }
        if in_triton_attrs {
            if let Some(serial) = trimmed.strip_prefix("Serial:") {
                let serial = serial.trim();
                if !serial.is_empty() {
                    info.serial = Some(serial.to_owned());
                }
            } else if trimmed.starts_with('[') {
                in_triton_attrs = false;
            }
        }
        if let Some((_, after)) = trimmed.split_once("Loaded Config for Local Selection Path for ")
            && let Some((_, path)) = after.rsplit_once(": ")
            && let Some(layout) = clean_layout_name(path.trim())
        {
            info.layout = Some(layout);
        }
    }
    info
}

/// Turns a Steam Input `.vdf` config path into a concise display label, skipping chord/empty configs.
pub fn clean_layout_name(path: &str) -> Option<String> {
    let file = path.rsplit('/').next()?.trim();
    let stem = file.strip_suffix(".vdf").unwrap_or(file);
    if stem.is_empty() || stem == "empty" || stem.starts_with("chord_") {
        return None;
    }
    if stem.starts_with("desktop_") {
        return Some("Desktop".to_owned());
    }
    let cleaned = stem
        .strip_prefix("controller_neptune_")
        .or_else(|| stem.strip_prefix("controller_triton_"))
        .or_else(|| stem.strip_prefix("controller_"))
        .unwrap_or(stem);
    if matches!(cleaned, "gamepad_joystick" | "gamepad_camera" | "gamepad") {
        return Some("Gamepad".to_owned());
    }
    let label = cleaned.replace('_', " ");
    let mut chars = label.chars();
    let first = chars.next()?.to_uppercase().to_string();
    Some(format!("{first}{}", chars.as_str()))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HidInfo {
    pub driver: Option<String>,
    pub transport: Transport,
    pub serial: Option<String>,
    /// True for Puck's control interface (`input6`), which carries no controller telemetry.
    pub is_dongle_control: bool,
}

/// Parses a `hidraw*/device/uevent` or `power_supply/*/device/uevent` for Valve Triton devices.
pub fn parse_hid_uevent(uevent: &str) -> Option<HidInfo> {
    let mut driver = None;
    let mut hid_id = None;
    let mut hid_phys = None;
    let mut hid_uniq = None;
    for line in uevent.lines() {
        if let Some(value) = line.strip_prefix("DRIVER=") {
            driver = Some(value.trim().to_owned());
        } else if let Some(value) = line.strip_prefix("HID_ID=") {
            hid_id = Some(value.trim());
        } else if let Some(value) = line.strip_prefix("HID_PHYS=") {
            hid_phys = Some(value.trim());
        } else if let Some(value) = line.strip_prefix("HID_UNIQ=") {
            let trimmed = value.trim();
            if !trimmed.is_empty() {
                hid_uniq = Some(trimmed.to_owned());
            }
        }
    }

    let hid_id = hid_id?;
    let mut parts = hid_id.split(':');
    let _bus = parts.next()?;
    let vendor = parts.next()?;
    let product = parts.next()?;
    if !vendor.eq_ignore_ascii_case("000028DE") {
        return None;
    }

    let input_num = hid_phys
        .and_then(|phys| phys.rsplit_once("/input"))
        .and_then(|(_, num)| num.parse::<u8>().ok());

    let (transport, is_dongle_control) = match product.to_ascii_uppercase().as_str() {
        "00001304" => {
            // Puck USB interfaces: input2..=input5 are controller slots 1..=4, input6 is dongle control.
            match input_num {
                Some(n @ 2..=5) => (Transport::Puck { slot: Some(n - 1) }, false),
                Some(6) => (Transport::Puck { slot: None }, true),
                _ => (Transport::Puck { slot: None }, false),
            }
        }
        "00001301" | "00001302" => (Transport::Wired, false),
        "00001303" => (Transport::Bluetooth, false),
        _ => return None,
    };

    Some(HidInfo {
        driver,
        transport,
        serial: hid_uniq,
        is_dongle_control,
    })
}

fn read_trimmed(path: &Path) -> Option<String> {
    fs::read_to_string(path)
        .ok()
        .map(|text| text.trim().to_owned())
}

/// Parses one `/sys/class/power_supply/steam-*` directory exposed by `hid-steam`.
pub fn parse_power_supply_dir(path: &Path) -> Option<Device> {
    let dir_name = path.file_name()?.to_str()?;
    if !dir_name.starts_with("steam-") {
        return None;
    }
    if read_trimmed(&path.join("type")).as_deref() != Some("Battery")
        || read_trimmed(&path.join("scope")).as_deref() != Some("Device")
        || read_trimmed(&path.join("present")).as_deref() == Some("0")
    {
        return None;
    }

    let level = read_trimmed(&path.join("capacity"))?
        .parse::<u8>()
        .ok()?
        .min(100);
    let charge = read_trimmed(&path.join("status"))
        .as_deref()
        .map_or(ChargeState::Unknown, ChargeState::from_sysfs);
    let voltage_mv = read_trimmed(&path.join("voltage_now"))
        .and_then(|value| value.parse::<i64>().ok())
        .and_then(|uv| u16::try_from(uv / 1000).ok())
        .filter(|&mv| mv > 0);
    let current_ma = read_trimmed(&path.join("current_now"))
        .and_then(|value| value.parse::<i64>().ok())
        .and_then(|ua| i16::try_from(ua / 1000).ok());
    let temp_mc = read_trimmed(&path.join("temp"))
        .and_then(|value| value.parse::<i32>().ok())
        .and_then(|tenths| i16::try_from(tenths.saturating_mul(100)).ok());

    let serial = dir_name
        .strip_prefix("steam-controller-")
        .and_then(|rest| rest.strip_suffix("-battery"))
        .or_else(|| dir_name.strip_prefix("steam-"))
        .filter(|serial| !serial.is_empty())
        .map(ToOwned::to_owned);

    let transport = fs::read_to_string(path.join("device/uevent"))
        .ok()
        .and_then(|uevent| parse_hid_uevent(&uevent))
        .map_or(Transport::Unknown, |info| info.transport);

    let id = serial.clone().unwrap_or_else(|| dir_name.to_owned());
    Some(Device {
        id,
        serial,
        dev_path: None,
        level,
        charge,
        transport,
        voltage_mv,
        system_voltage_mv: None,
        input_voltage_mv: None,
        current_ma,
        input_current_ma: None,
        temp_mc,
        rssi_dbm: None,
        poll_hz: None,
        layout: None,
        eta: None,
    })
}

#[cfg(test)]
#[path = "state_test.rs"]
mod tests;
