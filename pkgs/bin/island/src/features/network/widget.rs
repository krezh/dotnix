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
    theme::{BLUE, GREEN, MAUVE, OVERLAY2, PEACH, SKY, TEXT, YELLOW},
    tooltip::{Row, Tooltip},
};
use std::path::Path;

pub fn strength_color(strength: u8) -> u32 {
    match strength {
        60.. => GREEN,
        40.. => YELLOW,
        _ => PEACH,
    }
}

fn tip<'a>(state: &State, glyph: impl Fn(&str) -> Option<&'a Path>) -> Tooltip {
    let wifi = || Tooltip::named("Wi-Fi");
    let issue = match state.internet {
        Internet::Portal => Some("Sign in to get online"),
        Internet::None | Internet::Limited => Some("No internet"),
        _ => None,
    }
    .filter(|_| state.link.is_some());
    let color = if issue.is_some() { YELLOW } else { BLUE };
    let tip = if let Some(joining) = state.connecting() {
        wifi()
            .glyph(glyph("tab-network"), BLUE)
            .pill("Joining…", BLUE)
            .row(Row::new("Network", BLUE, joining.ssid.clone()))
    } else if let Some(radio) = state.wifi.as_ref().filter(|_| !state.on_cable()) {
        if !radio.enabled {
            return wifi()
                .glyph(glyph("network-wifi-off"), OVERLAY2)
                .pill("Off", OVERLAY2);
        }
        let Some(active) = radio.active() else {
            return wifi()
                .glyph(glyph("tab-network"), OVERLAY2)
                .pill("Not connected", OVERLAY2);
        };
        let strength = strength_color(active.strength);
        let band = if active.frequency > 0 {
            active.band()
        } else {
            ""
        };
        wifi().glyph(glyph("tab-network"), color).note(band).row(
            Row::new(
                "Network",
                if issue.is_some() { YELLOW } else { strength },
                active.ssid.clone(),
            )
            .figure(format!("{}%", active.strength), strength),
        )
    } else if let Some(wired) = state.wired.as_ref().filter(|wired| wired.active) {
        Tooltip::named("Ethernet")
            .glyph(glyph("network-wired"), color)
            .row(Row::new(
                "Network",
                if issue.is_some() { YELLOW } else { GREEN },
                wired.name.clone(),
            ))
    } else {
        return Tooltip::named("Network")
            .glyph(glyph("network-wired"), OVERLAY2)
            .pill("Not connected", OVERLAY2);
    };
    let tip = match issue.filter(|_| state.connecting().is_none()) {
        Some(issue) => tip.pill(issue, YELLOW),
        None => tip,
    };
    let ipv4 = state.link.as_ref().and_then(|link| link.ipv4.clone());
    tip.rows(ipv4.map(|ipv4| Row::new("IPv4", SKY, ipv4))).rows(
        state
            .active_vpn()
            .map(|vpn| Row::new("VPN", MAUVE, vpn.name.clone())),
    )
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
        .tooltip(tip(state, |key| w.glyph(key)))
        .on_click(w.toggle(Network::panel_handle()))
}

#[cfg(test)]
#[path = "widget_test.rs"]
mod tests;
