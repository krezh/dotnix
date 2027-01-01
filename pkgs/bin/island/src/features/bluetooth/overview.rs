//! What Bluetooth puts on the dashboard's overview: its switch, and the batteries of what is
//! connected.

use super::{Bluetooth, glyphs, runtime::Request, state::State};
use crate::{
    components::card,
    features::{Battery, PanelCx, Surface, battery},
    panel::{self, ActionTile, Block, Item, Lead, Mark, Trail, TrailButton},
    panels,
    theme::BLUE,
    ui::TITLE_SIZE,
};

pub fn switches(state: &State, p: &PanelCx<'_>) -> Vec<ActionTile> {
    if !state.available {
        return Vec::new();
    }
    let on = state.powered;
    let connected = state.connected().count();
    vec![ActionTile {
        glyph: p.glyph(if on { "bt-on" } else { "bt-off" }),
        label: "Bluetooth".into(),
        state: Some(match connected {
            _ if !on => "Off".into(),
            0 => "On".into(),
            1 => "1 connected".into(),
            count => format!("{count} connected").into(),
        }),
        color: BLUE,
        armed: on,
        on_click: p.call(move |bluetooth: &Bluetooth| bluetooth.send(Request::Power(Some(!on)))),
    }]
}

pub fn batteries(state: &State) -> Vec<Battery> {
    state
        .connected()
        .filter_map(|device| {
            Some(Battery {
                id: device.address.clone().into(),
                glyph: glyphs::device(&device.icon),
                name: device.name.clone().into(),
                level: device.battery?,
                charging: false,
            })
        })
        .collect()
}

pub fn device_cards(state: &State, p: &PanelCx<'_>) -> Vec<Block> {
    state
        .connected()
        .filter_map(|device| {
            let level = device.battery?;
            let mut detail = vec!["Bluetooth".to_owned()];
            if let Some(codec) = &device.codec {
                detail.push(codec.clone());
            }
            if let Some(rssi) = device.rssi {
                detail.push(format!("{rssi} dBm"));
            }
            let open = TrailButton {
                label: None,
                glyph: p.glyph("tab-bluetooth"),
                turned: false,
                tint: None,
                on_click: panel::on(|ui| ui.open(Bluetooth::panel_handle())),
            };
            let header = Item {
                id: format!("devices-bt-{}", device.address).into(),
                lead: Some(Lead {
                    mark: p
                        .glyph(glyphs::device(&device.icon))
                        .map(|path| Mark::Glyph(path, BLUE)),
                    size: Some(16.0),
                    whole: true,
                    ..Default::default()
                }),
                title: device.name.clone().into(),
                title_size: Some(TITLE_SIZE),
                trail: vec![Trail::Button(open)],
                ..Default::default()
            };
            Some(Block::Card(
                None,
                card::Size::Medium,
                vec![
                    Block::Item(header, Vec::new()),
                    panels::battery_bar(
                        format!("devices-bt-{}-battery", device.address),
                        detail.join(" · "),
                        Some(level),
                        battery::level_color(level),
                    ),
                ],
            ))
        })
        .collect()
}
