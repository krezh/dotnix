use std::{
    sync::mpsc::{self, RecvTimeoutError, Sender},
    time::Duration,
};

use tracing::{debug, info, warn};

use super::{
    actions, overview,
    read::{Tracker, read},
    state::{ChargeState, Device, Estimate, PuckInfo, Reading, Snapshot},
};
use crate::{
    bar_widget::BarWidget,
    control::{self, Command, Group, Report, Row, Shown, Takes},
    features::{Battery as Power, Feature, Feed, GlyphSpec, PanelCx, Refreshed, Surface, WidgetCx},
    panel::Block,
    stage::Panel,
    supervisor::Ended,
    theme::{BLUE, GREEN, LAVENDER, PEACH, RED, TEAL, YELLOW},
    tooltip::{AgendaRow, Tooltip},
    units::span,
};

const INTERVAL: Duration = Duration::from_secs(60);
const OFF_REFRESH_DELAY: Duration = Duration::from_secs(2);

enum Request {
    Refresh,
    Ping,
    PowerOff,
}

fn report(reading: &Reading) {
    match reading {
        Reading::Present(snapshot) if !snapshot.devices.is_empty() => {
            for device in &snapshot.devices {
                debug!(
                    id = device.id,
                    serial = ?device.serial,
                    level = device.level,
                    charge = ?device.charge,
                    transport = ?device.transport,
                    voltage_mv = ?device.voltage_mv,
                    system_voltage_mv = ?device.system_voltage_mv,
                    input_voltage_mv = ?device.input_voltage_mv,
                    current_ma = ?device.current_ma,
                    input_current_ma = ?device.input_current_ma,
                    temp_mc = ?device.temp_mc,
                    rssi_dbm = ?device.rssi_dbm,
                    poll_hz = ?device.poll_hz,
                    layout = ?device.layout,
                    eta = ?device.eta,
                    "controller reading"
                );
            }
        }
        Reading::Present(_) | Reading::Absent => debug!("no steam controller connected"),
        Reading::Failed(error) => warn!("cannot read steam controller: {error}"),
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

fn eta_text(eta: Estimate) -> String {
    match eta {
        Estimate::Remaining(secs) => format!("~{} left", span(secs)),
        Estimate::ToFull(secs) => format!("~{} to full", span(secs)),
    }
}

fn power_row(device: &Device) -> Option<AgendaRow> {
    let voltage_mv = device.voltage_mv?;
    let mut parts = vec![format!("{:.2} V", f32::from(voltage_mv) / 1000.0)];

    if let Some(current_ma) = device.current_ma.filter(|&ma| ma != 0) {
        let watts = (f32::from(voltage_mv) * f32::from(current_ma)) / 1_000_000.0;
        parts.push(format!("{current_ma} mA"));
        parts.push(format!("{:.2} W", watts.abs()));
    }

    let mut row = AgendaRow::new("Power", parts.join(" · "), BLUE);
    let mut details = Vec::new();
    if device.docked()
        && let Some(in_v) = device.input_voltage_mv
    {
        match device.input_current_ma.filter(|&ma| ma > 0) {
            Some(in_ma) => {
                let watts = (f32::from(in_v) * f32::from(in_ma)) / 1_000_000.0;
                details.push(format!(
                    "Dock {:.2} V · {in_ma} mA · {watts:.2} W",
                    f32::from(in_v) / 1000.0
                ));
            }
            None => details.push(format!("Dock {:.2} V", f32::from(in_v) / 1000.0)),
        }
    }
    if let Some(sys_v) = device.system_voltage_mv {
        details.push(format!("Rail {:.2} V", f32::from(sys_v) / 1000.0));
    }
    if !details.is_empty() {
        row.detail = Some(details.join(" · ").into());
    }
    Some(row)
}

fn puck_detail(puck: &PuckInfo) -> String {
    match &puck.serial {
        Some(serial) => format!(
            "Puck {serial} · {}/{} slots",
            puck.active_slots, puck.total_slots
        ),
        None => format!("Puck · {}/{} slots", puck.active_slots, puck.total_slots),
    }
}

fn device_rows(device: &Device, power: &Power, puck: Option<&PuckInfo>) -> Vec<AgendaRow> {
    let mut battery = AgendaRow::new(power.percent(), device.connection_label(), power.color());
    match device.charge {
        ChargeState::Charging => battery = battery.tagged("Charging"),
        ChargeState::Full => battery = battery.tagged("Full"),
        _ if power.low() => battery = battery.tagged("Low"),
        _ => {}
    }
    let mut battery_details = Vec::new();
    if let Some(eta) = device.eta {
        battery_details.push(eta_text(eta));
    }
    if let Some(serial) = &device.serial {
        battery_details.push(serial.clone());
    }
    if !battery_details.is_empty() {
        battery.detail = Some(battery_details.join(" · ").into());
    }
    let mut rows = vec![battery];

    if let Some(row) = power_row(device) {
        rows.push(row);
    }

    if let Some(temp_mc) = device.temp_mc {
        let temp_c = f32::from(temp_mc) / 1000.0;
        rows.push(AgendaRow::new(
            "Temperature",
            format!("{temp_c:.1}°C"),
            temp_color(temp_c),
        ));
    }

    match (device.rssi_dbm, device.poll_hz) {
        (Some(rssi), Some(hz)) => {
            let mut row =
                AgendaRow::new("Signal", format!("{rssi} dBm · {hz} Hz"), rssi_color(rssi));
            if let Some(puck) = puck {
                row.detail = Some(puck_detail(puck).into());
            }
            rows.push(row);
        }
        (Some(rssi), None) => {
            let mut row = AgendaRow::new("Signal", format!("{rssi} dBm"), rssi_color(rssi));
            if let Some(puck) = puck {
                row.detail = Some(puck_detail(puck).into());
            }
            rows.push(row);
        }
        (None, Some(hz)) => {
            let mut row = AgendaRow::new("Polling", format!("{hz} Hz"), GREEN);
            if let Some(puck) = puck {
                row.detail = Some(puck_detail(puck).into());
            }
            rows.push(row);
        }
        (None, None) => {}
    }

    if let Some(layout) = &device.layout {
        rows.push(AgendaRow::new("Layout", layout.clone(), LAVENDER));
    }

    rows
}

fn tip(snapshot: &Snapshot, powers: &[Power]) -> Tooltip {
    let devices = &snapshot.devices;
    if devices.len() == 1 {
        return Tooltip::Details {
            heading: powers[0].name.clone(),
            rows: device_rows(&devices[0], &powers[0], snapshot.puck.as_ref()),
        };
    }

    let rows = devices
        .iter()
        .zip(powers)
        .map(|(device, power)| {
            let mut row = AgendaRow::new(power.percent(), power.name.clone(), power.color());
            let mut details = vec![device.connection_label()];
            if let Some(voltage_mv) = device.voltage_mv {
                details.push(format!("{:.2} V", f32::from(voltage_mv) / 1000.0));
            }
            if let Some(temp_mc) = device.temp_mc {
                details.push(format!("{:.1}°C", f32::from(temp_mc) / 1000.0));
            }
            if let Some(rssi) = device.rssi_dbm {
                details.push(format!("{rssi} dBm"));
            }
            if let Some(hz) = device.poll_hz {
                details.push(format!("{hz} Hz"));
            }
            row.detail = Some(details.join(" · ").into());
            match device.charge {
                ChargeState::Charging => row.tagged("Charging"),
                ChargeState::Full => row.tagged("Full"),
                _ if power.low() => row.tagged("Low"),
                _ => row,
            }
        })
        .collect();
    let heading = match &snapshot.puck {
        Some(puck) => format!(
            "Steam Controllers · {}/{}",
            puck.active_slots, puck.total_slots
        ),
        None => "Steam Controllers".to_owned(),
    };
    Tooltip::Details {
        heading: heading.into(),
        rows,
    }
}

/// Picks the controller most worth surfacing on the bar: lowest non-charging first.
fn primary(powers: &[Power]) -> Option<&Power> {
    powers
        .iter()
        .min_by_key(|power| (power.charging, power.level))
}

fn status_rows(reading: &Reading) -> Vec<Row> {
    let Some(snapshot) = reading.snapshot() else {
        return Vec::new();
    };
    if snapshot.devices.is_empty() {
        return snapshot
            .puck
            .as_ref()
            .map(|puck| {
                let text = match &puck.serial {
                    Some(serial) => format!("Puck {serial} · idle (0/{})", puck.total_slots),
                    None => format!("Puck · idle (0/{})", puck.total_slots),
                };
                vec![Row::new("Steam Controller", Shown::Text(text))]
            })
            .unwrap_or_default();
    }

    let total = snapshot.devices.len();
    snapshot
        .devices
        .iter()
        .map(|device| {
            let mut parts = vec![format!("{}%", device.level), device.connection_label()];
            match device.charge {
                ChargeState::Charging => parts.push("Charging".to_owned()),
                ChargeState::Full => parts.push("Full".to_owned()),
                _ => {}
            }
            if let Some(eta) = device.eta {
                parts.push(eta_text(eta));
            }
            if let Some(temp_mc) = device.temp_mc {
                parts.push(format!("{:.1}°C", f32::from(temp_mc) / 1000.0));
            }
            if let Some(rssi) = device.rssi_dbm {
                parts.push(format!("{rssi} dBm"));
            }
            if let Some(hz) = device.poll_hz {
                parts.push(format!("{hz} Hz"));
            }
            if let Some(layout) = &device.layout {
                parts.push(layout.clone());
            }
            let mut row = Row::new(device.display_name(total), Shown::Text(parts.join(" · ")));
            if let Some(serial) = &device.serial {
                row = row.detail(serial.clone());
            }
            row
        })
        .collect()
}

fn worker(feed: &Feed<Refreshed<Reading>>, requests: &mpsc::Receiver<Request>) -> Ended {
    let mut tracker = Tracker::default();
    let mut last: Option<Reading> = None;
    let mut asked = false;

    loop {
        if asked
            && let Some(value) = last.clone()
            && !feed.publish(Refreshed {
                value,
                refreshing: true,
            })
        {
            return Ended::Unwanted;
        }

        let reading = read(&mut tracker);
        let changed = last.as_ref() != Some(&reading);
        if changed {
            report(&reading);
        }
        if asked || changed {
            last = Some(reading.clone());
            if !feed.publish(Refreshed {
                value: reading,
                refreshing: false,
            }) {
                return Ended::Unwanted;
            }
        }
        asked = false;
        let mut next_poll = INTERVAL;

        loop {
            match requests.recv_timeout(next_poll) {
                Ok(Request::Refresh) => {
                    asked = true;
                    break;
                }
                Ok(Request::Ping) => {
                    let devices = last.as_ref().map_or(&[][..], Reading::devices);
                    match actions::ping(devices) {
                        Ok(()) => info!("pinged steam controller"),
                        Err(error) => warn!("{error}"),
                    }
                }
                Ok(Request::PowerOff) => {
                    let devices = last.as_ref().map_or(&[][..], Reading::devices);
                    match actions::power_off(devices) {
                        Ok(()) => {
                            info!("powered off steam controller");
                            next_poll = OFF_REFRESH_DELAY;
                        }
                        Err(error) => warn!("{error}"),
                    }
                }
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => return Ended::Unwanted,
            }
        }
    }
}

pub struct Controller {
    requests: Sender<Request>,
}

impl Controller {
    pub fn refresh(&self) {
        let _ = self.requests.send(Request::Refresh);
    }

    pub fn ping(&self) {
        let _ = self.requests.send(Request::Ping);
    }

    pub fn power_off(&self) {
        let _ = self.requests.send(Request::PowerOff);
    }
}

impl Feature for Controller {
    const NAME: &'static str = "controller";

    const CONTROLS: &'static [Command] = &[Command {
        name: "controller",
        about: "Inspect or control the Steam Controller",
        group: Group::System,
        takes: Takes::Forms {
            forms: &[
                control::form(
                    "refresh",
                    control::Value::Nothing,
                    "Read the Steam Controller battery now",
                ),
                control::form(
                    "ping",
                    control::Value::Nothing,
                    "Play the Identify Controller haptic ping",
                ),
                control::form(
                    "off",
                    control::Value::Nothing,
                    "Power off the Steam Controller",
                ),
            ],
            bare: Some("Show the Steam Controller status"),
        },
        examples: &[
            "island ctl controller",
            "island ctl controller ping",
            "island ctl controller off",
        ],
    }];

    type State = Refreshed<Reading>;

    type Event = ();

    fn start(feed: Feed<Refreshed<Reading>>) -> Self {
        let (tx, requests) = mpsc::channel();
        feed.supervise(move |feed| worker(feed, &requests));
        Self { requests: tx }
    }

    fn batteries(&self, state: &Refreshed<Reading>) -> Vec<Power> {
        let devices = state.value.devices();
        let total = devices.len();
        devices
            .iter()
            .map(|device| Power {
                id: if total <= 1 {
                    "controller".into()
                } else {
                    format!("controller-{}", device.id).into()
                },
                glyph: "gamepad",
                name: device.display_name(total).into(),
                level: device.level,
                charging: device.charge.charging(),
            })
            .collect()
    }

    fn status(&self, state: &Self::State) -> Vec<Row> {
        status_rows(&state.value)
    }

    fn command(&self, state: &Self::State, args: &[&str]) -> Report {
        match args {
            [_] => {
                let rows = status_rows(&state.value);
                if rows.is_empty() {
                    Report::shows(vec![Row::new(
                        "Steam Controller",
                        Shown::Text("Not connected".to_owned()),
                    )])
                } else {
                    Report::shows(rows)
                }
            }
            [_, "refresh"] => {
                self.refresh();
                Report::did(Row::said("Reading the Steam Controller"))
            }
            [_, "ping"] => {
                self.ping();
                Report::did(Row::said("Pinging the Steam Controller"))
            }
            [_, "off"] => {
                self.power_off();
                Report::did(Row::said("Powering off the Steam Controller"))
            }
            _ => Report::default(),
        }
    }
}

impl Surface for Controller {
    const DASHBOARD_ORDER: u8 = 10;

    const GLYPHS: &'static [GlyphSpec] = &[
        ("gamepad", &["gamepad-2"]),
        ("controller-ping", &["bell-ring"]),
        ("controller-power", &["power"]),
    ];

    type Local = ();

    fn present(_: &str, state: &Refreshed<Reading>) -> bool {
        !state.value.devices().is_empty()
    }

    fn widget(
        &self,
        _: &str,
        state: &Refreshed<Reading>,
        w: &mut WidgetCx<'_>,
    ) -> Option<BarWidget> {
        let snapshot = state.value.snapshot()?;
        if snapshot.devices.is_empty() {
            return None;
        }
        let powers = self.batteries(state);
        let power = primary(&powers)?;
        Some(
            w.battery(power, state.refreshing)
                .tooltip(tip(snapshot, &powers))
                .on_click(w.toggle(Panel::Dashboard))
                .on_right(w.call(Controller::refresh)),
        )
    }

    fn device_cards(&self, state: &Refreshed<Reading>, p: &PanelCx<'_>) -> Vec<Block> {
        let devices = state.value.devices();
        let powers = self.batteries(state);
        devices
            .iter()
            .zip(&powers)
            .map(|(device, power)| overview::card(device, power, p))
            .collect()
    }
}
