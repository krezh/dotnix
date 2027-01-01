//! Steam Controller cards for the dashboard's Devices view.

use super::{
    Controller,
    state::{ChargeState, Device, Estimate},
};
use crate::{
    components::card::{Size, Title},
    features::{Battery as Power, PanelCx},
    panel::{Block, ButtonRow, IconButton, Meter, MeterShape, SharedString},
    panels,
    theme::{BLUE, GREEN, LAVENDER, OVERLAY2, PEACH, RED, TEAL, YELLOW},
    units::span,
};

fn eta_label(eta: Estimate) -> String {
    match eta {
        Estimate::Remaining(secs) => format!("~{} left", span(secs)),
        Estimate::ToFull(secs) => format!("~{} to full", span(secs)),
    }
}

fn temp_color(temp_c: f32) -> u32 {
    if temp_c >= 50.0 {
        RED
    } else if temp_c >= 40.0 {
        PEACH
    } else {
        TEAL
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

fn figure(label: &str, amount: String, unit: &str, color: u32) -> Meter {
    Meter {
        glyph: None,
        caption: SharedString::default(),
        label: label.to_owned().into(),
        level: None,
        color,
        shape: MeterShape::History {
            amount: amount.into(),
            unit: unit.to_owned().into(),
            history: None,
            phase: None,
        },
        on_click: None,
    }
}

fn battery_detail(device: &Device) -> String {
    let mut parts = Vec::new();
    match device.charge {
        ChargeState::Charging => parts.push("Charging".to_owned()),
        ChargeState::Full => parts.push("Full".to_owned()),
        _ => {}
    }
    if let Some(eta) = device.eta {
        parts.push(eta_label(eta));
    }
    parts.join(" · ")
}

fn meta_caption(device: &Device) -> String {
    let mut parts = Vec::new();
    if device.docked()
        && let Some(in_v) = device.input_voltage_mv
    {
        match device.input_current_ma.filter(|&ma| ma > 0) {
            Some(in_ma) => {
                let watts = (f32::from(in_v) * f32::from(in_ma)) / 1_000_000.0;
                parts.push(format!(
                    "Dock {:.2} V · {watts:.2} W",
                    f32::from(in_v) / 1000.0
                ));
            }
            None => parts.push(format!("Dock {:.2} V", f32::from(in_v) / 1000.0)),
        }
    } else if let Some(voltage_mv) = device.voltage_mv
        && device.rssi_dbm.is_some()
    {
        parts.push(format!("{:.2} V", f32::from(voltage_mv) / 1000.0));
    }
    if let Some(hz) = device.poll_hz {
        parts.push(format!("{hz} Hz"));
    }
    if let Some(layout) = &device.layout {
        parts.push(layout.clone());
    }
    if let Some(serial) = &device.serial {
        parts.push(serial.clone());
    }
    parts.join(" · ")
}

pub fn card(device: &Device, power: &Power, p: &PanelCx<'_>) -> Block {
    let mut blocks = vec![panels::battery_bar(
        format!("devices-controller-{}-battery", device.id),
        battery_detail(device),
        Some(device.level),
        power.color(),
    )];

    let mut figures = Vec::new();
    if let Some(rssi) = device.rssi_dbm {
        figures.push(figure("Signal", rssi.to_string(), "dBm", rssi_color(rssi)));
    } else if let Some(voltage_mv) = device.voltage_mv {
        figures.push(figure(
            "Voltage",
            format!("{:.2}", f32::from(voltage_mv) / 1000.0),
            "V",
            BLUE,
        ));
    }
    if let Some(temp_mc) = device.temp_mc {
        let temp_c = f32::from(temp_mc) / 1000.0;
        figures.push(figure(
            "Temp",
            format!("{temp_c:.1}"),
            "°C",
            temp_color(temp_c),
        ));
    }
    if !figures.is_empty() {
        blocks.push(Block::Meters(figures.len(), figures));
    }
    let caption = meta_caption(device);
    if !caption.is_empty() {
        blocks.push(Block::caption(caption, OVERLAY2));
    }

    let ping = IconButton {
        glyph: p.glyph("controller-ping"),
        color: Some(BLUE),
        label: "Ping".into(),
        active: false,
        badge: None,
        enabled: true,
        busy: false,
        on_click: p.call(Controller::ping),
    };
    let off = IconButton {
        glyph: p.glyph("controller-power"),
        color: Some(if device.docked() { PEACH } else { RED }),
        label: "Power off".into(),
        active: false,
        badge: None,
        enabled: true,
        busy: false,
        on_click: p.call(Controller::power_off),
    };
    blocks.push(Block::Buttons(ButtonRow {
        lead: None,
        buttons: vec![ping, off],
        compact: false,
        indent: 0.0,
        menu: None,
        end: false,
        fill: true,
        labels: true,
    }));

    let title = Title::with_detail(power.name.clone(), device.connection_label())
        .glyph(p.glyph("gamepad"), LAVENDER);
    Block::Card(Some(title), Size::Medium, blocks)
}
