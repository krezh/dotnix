//! The bar widget: the Bluetooth glyph, blue while Bluetooth is on, with the lowest battery of what
//! is connected beside it when anything connected reports one.

use super::{Bluetooth, state::State};
use crate::{
    bar::ICON_GAP,
    bar_widget::{BarWidget, Gauge},
    features::{Surface, WidgetCx, battery},
    theme::{BLUE, OVERLAY2},
    tooltip::{AgendaRow, Tooltip},
    units::plural,
};

fn tip(state: &State) -> Tooltip {
    if !state.available {
        return Tooltip::text("No Bluetooth adapter");
    }
    if !state.powered {
        return Tooltip::text("Bluetooth is off");
    }
    let mut devices: Vec<_> = state.connected().collect();
    if devices.is_empty() {
        return Tooltip::text("Nothing connected");
    }
    devices.sort_by_key(|device| device.battery.unwrap_or(u8::MAX));
    let heading = plural(devices.len(), "connected device", "connected devices").into();
    let rows = devices
        .into_iter()
        .map(|device| {
            let Some(level) = device.battery else {
                return AgendaRow::new("—", device.name.clone(), OVERLAY2);
            };
            let row = AgendaRow::new(
                format!("{level}%"),
                device.name.clone(),
                battery::level_color(level),
            );
            if level <= battery::low_at() {
                row.tagged("Low")
            } else {
                row
            }
        })
        .collect();
    Tooltip::Details { heading, rows }
}

pub fn widget(state: &State, w: &mut WidgetCx<'_>) -> BarWidget {
    let on = state.available && state.powered;
    let busy = state.devices.iter().any(|device| device.busy.is_some());
    let color = if on { BLUE } else { OVERLAY2 };
    let glyph = w.glyph(if on { "bt-on" } else { "bt-off" });
    let base = match state.lowest_battery() {
        Some(level) => w.gauge(Gauge {
            glyph,
            glyph_color: color,
            busy,
            level: Some(f32::from(level) / 100.0),
            level_color: battery::level_color(level),
        }),
        None => w.base().gap(ICON_GAP).glyph(glyph, color),
    };
    base.tooltip(tip(state))
        .on_click(w.toggle(Bluetooth::panel_handle()))
}

#[cfg(test)]
#[path = "widget_test.rs"]
mod tests;
