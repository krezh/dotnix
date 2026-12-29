use std::{fs, path::PathBuf, time::SystemTime};

use super::*;

#[test]
fn decodes_discharging_triton_battery_report() {
    // Live capture from a 2026 Steam Controller over Puck (28de:1304), off the dock.
    let packet = [
        0x43, 0x01, 0x61, 0x21, 0x10, 0x2c, 0x10, 0xf0, 0x00, 0x00, 0x00, 0x00, 0x00, 0xf8, 0x63,
    ];
    let parsed = parse_battery_report(&packet).unwrap();
    assert_eq!(parsed.charge, ChargeState::Discharging);
    assert_eq!(parsed.level, 97);
    assert_eq!(parsed.battery_voltage_mv, 4129);
    assert_eq!(parsed.system_voltage_mv, 4140);
    assert_eq!(parsed.input_voltage_mv, 240);
    assert_eq!(parsed.battery_current_ma, 0);
    assert_eq!(parsed.input_current_ma, 0);
    assert_eq!(parsed.temp_mc, 25592);
}

#[test]
fn decodes_docked_full_triton_battery_report() {
    // Live capture from the same controller seated on the Puck.
    let packet = [
        0x43, 0x04, 0x64, 0x1e, 0x10, 0xa4, 0x10, 0xec, 0x13, 0x00, 0x00, 0x5d, 0x00, 0xf8, 0x63,
    ];
    let parsed = parse_battery_report(&packet).unwrap();
    assert_eq!(parsed.charge, ChargeState::Full);
    assert!(parsed.charge.charging());
    assert_eq!(parsed.level, 100);
    assert_eq!(parsed.battery_voltage_mv, 4126);
    assert_eq!(parsed.system_voltage_mv, 4260);
    assert_eq!(parsed.input_voltage_mv, 5100);
    assert_eq!(parsed.battery_current_ma, 0);
    assert_eq!(parsed.input_current_ma, 93);
    assert_eq!(parsed.temp_mc, 25592);
}

#[test]
fn decodes_wireless_rssi_report() {
    let docked = [
        0x7b, 0xf6, 0x01, 0x85, 0x00, 0x00, 0x00, 0x04, 0x00, 0xec, 0x00, 0x4e, 0x02,
    ];
    let handheld = [
        0x7b, 0xf9, 0x01, 0x85, 0x00, 0x00, 0x00, 0x03, 0x00, 0xdc, 0x00, 0x4e, 0x02,
    ];
    assert_eq!(parse_wireless_report(&docked), Some(-20));
    assert_eq!(parse_wireless_report(&handheld), Some(-36));
    assert_eq!(parse_wireless_report(&[0x42; 13]), None);
}

#[test]
fn builds_verified_triton_action_reports() {
    assert_eq!(
        haptic_script_report(SIDE_TRACKPAD_BOTH, SCRIPT_PING, 0),
        [0x85, 0x02, 0x0c, 0x00]
    );

    let off = power_off_report();
    assert_eq!(&off[..7], &[0x01, 0x9f, 0x04, 0x6f, 0x66, 0x66, 0x21]);
    assert!(off[7..].iter().all(|&b| b == 0));
}

#[test]
fn estimates_charge_and_discharge_duration() {
    // 50% remaining of 8.39 Wh at 4.0 V * 1.0 A = 4.0 W -> ~1.05 h (~3776 s).
    let charging = estimate_time(
        ChargeState::Charging,
        50,
        Some(4000),
        Some(1000),
        None,
    );
    assert!(matches!(charging, Some(Estimate::ToFull(secs)) if (3700..=3850).contains(&secs)));

    // 4% drop over 1 hour with 80% remaining -> 20 hours left (72_000 s).
    let discharging = estimate_time(
        ChargeState::Discharging,
        80,
        Some(3950),
        Some(0),
        Some((Duration::from_secs(3600), 84)),
    );
    assert_eq!(discharging, Some(Estimate::Remaining(72_000)));

    // Too short a baseline window should not extrapolate noisy numbers.
    let noisy = estimate_time(
        ChargeState::Discharging,
        96,
        Some(4100),
        Some(0),
        Some((Duration::from_secs(60), 98)),
    );
    assert_eq!(noisy, None);
}

#[test]
fn parses_steam_controller_log_serial_and_layout() {
    let log = "\
[2026-12-29 21:58:09] Loaded Config for Local Selection Path for App ID 443510, Controller 0: controller_base/chord_triton.vdf
[2026-12-29 21:58:10] Loaded Config for Local Selection Path for App ID 413080, Controller 0: controller_base/desktop_neptune.vdf
[2026-12-29 21:59:20] !! Controller 4 attributes (wireless):
  Type: 10
  ProductID: 4866
  Serial: FXA9963703258
  Capabilities: 000000004165bfff
[2026-12-29 21:59:20] Loaded Config for Local Override Path for App ID 413080, Controller 4: /home/krezh/.local/share/Steam//controller_base/empty.vdf
[2026-12-29 22:29:13] Loaded Config for Local Selection Path for App ID 1371980, Controller 0: /home/krezh/.local/share/Steam//controller_base/templates/controller_neptune_gamepad_joystick.vdf
";
    let info = parse_steam_controller_log(log);
    assert_eq!(info.serial.as_deref(), Some("FXA9963703258"));
    assert_eq!(info.layout.as_deref(), Some("Gamepad"));
    assert_eq!(
        clean_layout_name("controller_base/desktop_neptune.vdf").as_deref(),
        Some("Desktop")
    );
    assert_eq!(clean_layout_name("controller_base/empty.vdf"), None);
    assert_eq!(clean_layout_name("controller_base/chord_triton.vdf"), None);
}

#[test]
fn parses_puck_slots_and_skips_dongle_control() {
    let slot1 = "\
DRIVER=hid-steam
HID_ID=0003:000028DE:00001304
HID_NAME=Valve Software Steam Controller Puck
HID_PHYS=usb-0000:10:00.4-2.4.1.4/input2
HID_UNIQ=
";
    let info = parse_hid_uevent(slot1).unwrap();
    assert_eq!(info.driver.as_deref(), Some("hid-steam"));
    assert_eq!(info.transport, Transport::Puck { slot: Some(1) });
    assert!(!info.is_dongle_control);

    let dongle = "\
DRIVER=hid-steam
HID_ID=0003:000028DE:00001304
HID_NAME=Valve Software Steam Controller Puck
HID_PHYS=usb-0000:10:00.4-2.4.1.4/input6
HID_UNIQ=FXB996370224A
";
    let info = parse_hid_uevent(dongle).unwrap();
    assert!(info.is_dongle_control);
    assert_eq!(info.serial.as_deref(), Some("FXB996370224A"));

    let wired = "\
DRIVER=hid-steam
HID_ID=0003:000028DE:00001302
HID_PHYS=usb-0000:10:00.4-2.4.1.4/input2
HID_UNIQ=FXA9963703258
";
    let info = parse_hid_uevent(wired).unwrap();
    assert_eq!(info.transport, Transport::Wired);
    assert!(!info.is_dongle_control);
    assert_eq!(info.serial.as_deref(), Some("FXA9963703258"));
}

#[test]
fn parses_hid_steam_power_supply_directory() {
    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir: PathBuf = std::env::temp_dir()
        .join(format!("island-controller-test-{stamp}"))
        .join("steam-FXA9963703258");
    fs::create_dir_all(dir.join("device")).unwrap();
    fs::write(dir.join("type"), "Battery\n").unwrap();
    fs::write(dir.join("scope"), "Device\n").unwrap();
    fs::write(dir.join("present"), "1\n").unwrap();
    fs::write(dir.join("capacity"), "84\n").unwrap();
    fs::write(dir.join("status"), "Charging\n").unwrap();
    fs::write(dir.join("voltage_now"), "4080000\n").unwrap();
    fs::write(dir.join("current_now"), "450000\n").unwrap();
    fs::write(dir.join("temp"), "275\n").unwrap();
    fs::write(
        dir.join("device/uevent"),
        "HID_ID=0003:000028DE:00001304\nHID_PHYS=usb-0000:10:00.4-2.4.1.4/input2\n",
    )
    .unwrap();

    let device = parse_power_supply_dir(&dir).unwrap();
    let _ = fs::remove_dir_all(dir.parent().unwrap());

    assert_eq!(device.id, "FXA9963703258");
    assert_eq!(device.serial.as_deref(), Some("FXA9963703258"));
    assert_eq!(device.level, 84);
    assert_eq!(device.charge, ChargeState::Charging);
    assert_eq!(device.transport, Transport::Puck { slot: Some(1) });
    assert_eq!(device.voltage_mv, Some(4080));
    assert_eq!(device.current_ma, Some(450));
    assert_eq!(device.temp_mc, Some(27500));
}
