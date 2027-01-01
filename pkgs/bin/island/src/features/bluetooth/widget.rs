//! The bar widget: the Bluetooth glyph, blue while Bluetooth is on, with the lowest battery of what
//! is connected beside it when anything connected reports one.

use super::{Bluetooth, state::State};
use crate::{
    bar::ICON_GAP,
    bar_widget::{BarWidget, Gauge},
    features::{Surface, WidgetCx, battery},
    theme::{BLUE, OVERLAY2, RED},
    tooltip::{Row, Tooltip},
};
use std::path::Path;

/// What is connected, the emptiest first.
fn tip(state: &State, glyph: Option<&Path>) -> Tooltip {
    let tip = Tooltip::named("Bluetooth");
    if !state.available {
        return tip.glyph(glyph, OVERLAY2).pill("No adapter", OVERLAY2);
    }
    if !state.powered {
        return tip.glyph(glyph, OVERLAY2).pill("Off", OVERLAY2);
    }
    let tip = tip.glyph(glyph, BLUE);
    let mut devices: Vec<_> = state.connected().collect();
    if devices.is_empty() {
        return tip.pill("Nothing connected", OVERLAY2);
    }
    devices.sort_by_key(|device| device.battery.unwrap_or(u8::MAX));
    let low = devices
        .iter()
        .filter(|device| {
            device
                .battery
                .is_some_and(|level| level <= battery::low_at())
        })
        .count();
    let tip = if low > 0 {
        tip.pill(format!("{low} low"), RED)
    } else {
        tip
    };
    tip.rows(devices.into_iter().map(|device| {
        let (level, color) = device.battery.map_or_else(
            || ("—".to_owned(), OVERLAY2),
            |level| (format!("{level}%"), battery::level_color(level)),
        );
        Row::new(device.kind(), color, device.name.clone()).figure(level, color)
    }))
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
    base.tooltip(tip(state, glyph))
        .on_click(w.toggle(Bluetooth::panel_handle()))
}

#[cfg(test)]
#[path = "widget_test.rs"]
mod tests;
