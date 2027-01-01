//! What the controller's widget says when pointed at: one controller in full, or a row for each.

use std::path::Path;

use super::{
    feature::eta_text,
    state::{ChargeState, Device, PuckInfo, Snapshot, Transport},
};
use crate::{
    features::Battery as Power,
    theme::{GREEN, LAVENDER, PEACH, RED, SKY, TEAL, YELLOW},
    tooltip::{Row, Tooltip},
};

fn temp_color(temp_c: f32) -> u32 {
    if temp_c >= 50.0 {
        RED
    } else if temp_c >= 40.0 {
        PEACH
    } else {
        GREEN
    }
}

fn rssi_color(rssi_dbm: i8) -> u32 {
    if rssi_dbm >= -60 {
        GREEN
    } else if rssi_dbm >= -75 {
        YELLOW
    } else {
        PEACH
    }
}

fn volts(millivolts: u16) -> String {
    format!("{:.2} V", f32::from(millivolts) / 1000.0)
}

fn watts(millivolts: u16, milliamps: i16) -> String {
    let watts = f32::from(millivolts) * f32::from(milliamps) / 1_000_000.0;
    format!("{milliamps} mA · {:.2} W", watts.abs())
}

fn degrees(millidegrees: i16) -> String {
    format!("{:.1}°C", f32::from(millidegrees) / 1000.0)
}

fn state(device: &Device, power: &Power) -> Option<(&'static str, u32)> {
    match device.charge {
        ChargeState::Charging => Some(("Charging", GREEN)),
        ChargeState::Full => Some(("Full", GREEN)),
        _ if power.low() => Some(("Low", RED)),
        _ => None,
    }
}

fn power_row(device: &Device) -> Option<Row> {
    let voltage = device.voltage_mv?;
    let drawn = device.current_ma.filter(|&current| current != 0);
    let mut supplies = Vec::new();
    if let Some(dock) = device.input_voltage_mv.filter(|_| device.docked()) {
        let given = device
            .input_current_ma
            .filter(|&current| current > 0)
            .map(|current| format!(" · {}", watts(dock, current)))
            .unwrap_or_default();
        supplies.push(format!("Dock {}{given}", volts(dock)));
    }
    if let Some(rail) = device.system_voltage_mv {
        supplies.push(format!("Rail {}", volts(rail)));
    }
    Some(
        Row::new("Power", YELLOW, volts(voltage))
            .quiet(
                drawn
                    .map(|current| watts(voltage, current))
                    .unwrap_or_default(),
            )
            .detail(supplies.join(" · ")),
    )
}

fn signal_row(device: &Device) -> Option<Row> {
    let polled = device.poll_hz.map(|hz| format!("{hz} Hz"));
    match (device.rssi_dbm, polled) {
        (Some(rssi), polled) => Some(
            Row::new("Signal", rssi_color(rssi), format!("{rssi} dBm"))
                .tinted()
                .quiet(polled.unwrap_or_default()),
        ),
        (None, Some(polled)) => Some(Row::new("Polling", GREEN, polled)),
        (None, None) => None,
    }
}

fn link_row(device: &Device, puck: Option<&PuckInfo>) -> Option<Row> {
    match device.transport {
        Transport::Puck { slot } => {
            let label = if device.docked() {
                "Docked"
            } else {
                "Wireless"
            };
            let mut name = "Puck".to_owned();
            if let Some(serial) = puck.and_then(|puck| puck.serial.as_ref()) {
                name = format!("Puck {serial}");
            }
            if let Some(slot) = slot.filter(|slot| *slot > 1) {
                name.push_str(&format!(", slot {slot}"));
            }
            Some(Row::new(label, SKY, name).quiet(puck.map(slots).unwrap_or_default()))
        }
        Transport::Wired => Some(Row::new("Wired", SKY, "USB")),
        Transport::Bluetooth => Some(Row::new("Wireless", SKY, "Bluetooth")),
        Transport::Unknown => None,
    }
}

fn slots(puck: &PuckInfo) -> String {
    format!("{}/{} slots", puck.active_slots, puck.total_slots)
}

fn one(device: &Device, power: &Power, puck: Option<&PuckInfo>) -> Tooltip {
    let mut tip = Tooltip::named(power.name.clone());
    if let Some(serial) = &device.serial {
        tip = tip.note(serial.clone());
    }
    if let Some((state, color)) = state(device, power) {
        tip = tip.pill(state, color);
    }
    let battery = Row::new("Battery", power.color(), power.percent())
        .tinted()
        .quiet(device.eta.map(eta_text).unwrap_or_default());
    let temperature = device.temp_mc.map(|temp| {
        let color = temp_color(f32::from(temp) / 1000.0);
        Row::new("Temperature", color, degrees(temp)).tinted()
    });
    let layout = device
        .layout
        .as_ref()
        .map(|layout| Row::new("Layout", LAVENDER, layout.clone()));
    tip.row(battery)
        .rows(power_row(device))
        .rows(temperature)
        .apart(
            signal_row(device)
                .into_iter()
                .chain(link_row(device, puck))
                .chain(layout),
        )
}

/// A controller among several: its level, and everything else it says on the same line.
fn brief(device: &Device, power: &Power) -> Row {
    let (slot, link) = match device.transport {
        Transport::Puck { slot } => (slot, if device.docked() { "Docked" } else { "Puck" }),
        Transport::Wired => (None, "USB"),
        Transport::Bluetooth => (None, "Bluetooth"),
        Transport::Unknown => (None, "Connected"),
    };
    let label = match (slot, &device.serial) {
        (Some(slot), _) => format!("Slot {slot}"),
        (None, Some(serial)) => serial.clone(),
        (None, None) => "Controller".to_owned(),
    };
    let charge = state(device, power)
        .filter(|_| !power.low())
        .map(|(state, _)| state.to_owned());
    let facts: Vec<String> = charge
        .into_iter()
        .chain([link.to_owned()])
        .chain(device.temp_mc.map(degrees))
        .chain(device.rssi_dbm.map(|rssi| format!("{rssi} dBm")))
        .chain(device.poll_hz.map(|hz| format!("{hz} Hz")))
        .chain(device.voltage_mv.map(volts))
        .collect();
    Row::new(label, power.color(), power.percent())
        .tinted()
        .quiet(facts.join(" · "))
}

pub(super) fn tip(snapshot: &Snapshot, powers: &[Power], glyph: Option<&Path>) -> Tooltip {
    let puck = snapshot.puck.as_ref();
    if let ([device], [power]) = (snapshot.devices.as_slice(), powers) {
        return one(device, power, puck).glyph(glyph, TEAL);
    }
    let mut tip = Tooltip::named("Steam Controllers").glyph(glyph, TEAL);
    if let Some(puck) = puck {
        tip = tip.note(slots(puck));
    }
    let low = powers.iter().filter(|power| power.low()).count();
    if low > 0 {
        tip = tip.pill(format!("{low} low"), RED);
    }
    tip.rows(
        snapshot
            .devices
            .iter()
            .zip(powers)
            .map(|(device, power)| brief(device, power)),
    )
}
