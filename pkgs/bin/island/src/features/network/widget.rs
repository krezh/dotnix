//! The bar widget: the Wi-Fi signal with its strength beside it, or the cable, and the VPN shield
//! while one is on.

use super::{
    Network, glyphs,
    state::{Internet, State},
};
use crate::{
    bar::ICON_GAP,
    bar_widget::{BarWidget, Gauge},
    features::{Surface, WidgetCx},
    theme::{GREEN, MAUVE, OVERLAY2, PEACH, TEXT, YELLOW},
    tooltip::{AgendaRow, Tooltip},
};

pub fn strength_color(strength: u8) -> u32 {
    match strength {
        60.. => GREEN,
        40.. => YELLOW,
        _ => PEACH,
    }
}

fn tip(state: &State) -> Tooltip {
    let mut rows = Vec::new();
    let issue = match state.internet {
        Internet::Portal => Some("Sign in to get online"),
        Internet::None | Internet::Limited => Some("No internet access"),
        _ => None,
    }
    .filter(|_| state.link.is_some());
    let heading = if let Some(joining) = state.connecting() {
        format!("Joining {}…", joining.ssid)
    } else if let Some(wifi) = state.wifi.as_ref().filter(|_| !state.on_cable()) {
        if !wifi.enabled {
            return Tooltip::text("Wi-Fi is off");
        }
        let Some(active) = wifi.active() else {
            return Tooltip::text("Not connected");
        };
        let strength = format!("{}%", active.strength);
        if let Some(problem) = issue {
            rows.push(AgendaRow::new("Wi-Fi", active.ssid.clone(), YELLOW).tagged(strength));
            problem.to_owned()
        } else {
            if active.frequency > 0 {
                rows.push(AgendaRow::new(
                    "Wi-Fi",
                    active.band(),
                    strength_color(active.strength),
                ));
            }
            format!("{} · {strength}", active.ssid)
        }
    } else if let Some(wired) = state.wired.as_ref().filter(|wired| wired.active) {
        if let Some(problem) = issue {
            rows.push(AgendaRow::new("Ethernet", wired.name.clone(), YELLOW));
            problem.to_owned()
        } else {
            wired.name.clone()
        }
    } else {
        return Tooltip::text("No connection");
    };
    if let Some(ipv4) = state.link.as_ref().and_then(|link| link.ipv4.as_ref()) {
        rows.push(AgendaRow::new("IPv4", ipv4.clone(), crate::theme::BLUE));
    }
    if let Some(vpn) = state.active_vpn() {
        rows.push(AgendaRow::new("VPN", vpn.name.clone(), MAUVE));
    }
    Tooltip::Details {
        heading: heading.into(),
        rows,
    }
}

pub fn widget(state: &State, w: &mut WidgetCx<'_>) -> BarWidget {
    let glyph = w.glyph(glyphs::link(state));
    let active = state
        .wifi
        .as_ref()
        .filter(|wifi| wifi.enabled && !state.on_cable())
        .and_then(|wifi| wifi.active());
    let joining = state.connecting().is_some();
    let connected = active.is_some() || state.wired.as_ref().is_some_and(|wired| wired.active);
    let color = if connected && state.internet.missing() {
        YELLOW
    } else if connected || joining {
        TEXT
    } else {
        OVERLAY2
    };
    let base = match active {
        Some(active) => w.gauge(Gauge {
            glyph,
            glyph_color: color,
            busy: joining,
            level: Some(f32::from(active.strength) / 100.0),
            level_color: strength_color(active.strength),
        }),
        None => w.base().gap(ICON_GAP).glyph(glyph, color),
    };
    let shield = state.active_vpn().and_then(|_| w.glyph("network-vpn"));
    base.glyph(shield, MAUVE)
        .tooltip(tip(state))
        .on_click(w.toggle(Network::panel_handle()))
}

#[cfg(test)]
#[path = "widget_test.rs"]
mod tests;
