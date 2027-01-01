use std::{
    any::Any,
    sync::{
        Arc, LazyLock, Mutex, Weak,
        mpsc::{self, Sender},
    },
    time::Duration,
};

use serde_json::Value;
use tracing::{debug, warn};

use super::{Battery as Power, Feature, Feed, PanelCx, Refreshed, Surface, Wake, WidgetCx};
use crate::{
    bar_widget::{BarWidget, Gauge},
    components::card,
    panel::{Block, Item, Lead, Mark, Slider, Trail, TrailButton},
    panels, run,
    stage::Panel,
    sync::{Watchers, Watching, lock},
    theme::{BLUE, GREEN, MAUVE, OVERLAY2, RED, TEAL, TEXT},
    tooltip::{Row, Tooltip},
    ui::TITLE_SIZE,
};

const INTERVAL: Duration = Duration::from_secs(60);
/// While the audio panel shows ChatMix, so turning the dial shows up soon.
const WATCHED_INTERVAL: Duration = Duration::from_secs(2);
const TIMEOUT: Duration = Duration::from_secs(15);

/// The latest reading, for the audio panel.
static LATEST: Mutex<Option<Battery>> = Mutex::new(None);
static WATCHERS: LazyLock<Watchers> = LazyLock::new(Watchers::default);
/// Wakes the worker, for as long as the feature runs.
static WAKE: Mutex<Weak<Sender<Wake>>> = Mutex::new(Weak::new());

pub fn latest() -> Option<Battery> {
    lock(&LATEST).clone()
}

/// Keeps readings frequent until the returned watch is dropped.
pub fn watch() -> Watching {
    WATCHERS.watch(|| {
        if let Some(wake) = lock(&WAKE).upgrade() {
            let _ = wake.send(Wake::Retimed);
        }
    })
}

fn interval() -> Duration {
    if WATCHERS.watching() {
        WATCHED_INTERVAL
    } else {
        INTERVAL
    }
}

/// Game and chat volume, 0 to 1, from the dial's 0 (all game) to 128 (all chat).
pub fn chatmix(value: i64) -> (f32, f32) {
    const MIDDLE: f32 = 64.0;
    let value = value.clamp(0, 128) as f32;
    let game = ((128.0 - value) / MIDDLE).min(1.0);
    let chat = (value / MIDDLE).min(1.0);
    (game, chat)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Battery {
    pub name: String,
    pub level: Option<u8>,
    pub charging: bool,
    pub chatmix: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Reading {
    #[default]
    Absent,
    Present(Battery),
    Failed(String),
}

fn read() -> Reading {
    let output = match run::output("headsetcontrol", &["-o", "json"], TIMEOUT) {
        Ok(output) => output,
        Err(error) => return Reading::Failed(error),
    };
    let Ok(report) = serde_json::from_str::<Value>(&output.stdout) else {
        return Reading::Failed(output.failure("invalid output from headsetcontrol"));
    };
    report["devices"]
        .as_array()
        .into_iter()
        .flatten()
        .find_map(|device| {
            let battery = device.get("battery")?;
            let status = battery["status"].as_str().unwrap_or("BATTERY_UNAVAILABLE");
            if status == "BATTERY_UNAVAILABLE" {
                return None;
            }
            Some(Battery {
                name: device["device"]
                    .as_str()
                    .or_else(|| device["product"].as_str())
                    .unwrap_or("Headset")
                    .to_owned(),
                level: battery["level"]
                    .as_i64()
                    .and_then(|level| u8::try_from(level).ok()),
                charging: status == "BATTERY_CHARGING",
                chatmix: device["chatmix"].as_i64(),
            })
        })
        .map_or(Reading::Absent, Reading::Present)
}

fn reading() -> Reading {
    let reading = read();
    *lock(&LATEST) = match &reading {
        Reading::Present(battery) => Some(battery.clone()),
        _ => None,
    };
    reading
}

fn report(reading: &Reading) {
    match reading {
        Reading::Present(battery) => debug!(
            name = battery.name,
            level = ?battery.level,
            charging = battery.charging,
            "headset reading"
        ),
        Reading::Absent => debug!("no headset"),
        Reading::Failed(error) => warn!("cannot read the headset: {error}"),
    }
}

fn tip(battery: &Battery) -> Tooltip {
    let level = battery
        .level
        .map_or_else(|| "—".to_owned(), |level| format!("{level}%"));
    let color = if battery.charging {
        GREEN
    } else {
        battery.level.map_or(OVERLAY2, super::battery::level_color)
    };
    let mut row = Row::new("Battery", color, level).tinted();
    if battery.charging {
        row = row.pill("Charging", GREEN);
    } else if battery
        .level
        .is_some_and(|level| level <= super::battery::low_at())
    {
        row = row.pill("Low", RED);
    }
    let mix = battery
        .chatmix
        .filter(|value| (0..=128).contains(value))
        .map(mix_row);
    Tooltip::named(battery.name.clone()).row(row).rows(mix)
}

/// The side the dial turned down, as the other is always at its full volume.
fn mix_row(value: i64) -> Row {
    let (game, chat) = chatmix(value);
    let lowered = |name: &'static str, share: f32, color| {
        Row::new("ChatMix", MAUVE, name).figure(format!("{:.0}%", (share * 100.0).round()), color)
    };
    if game < chat {
        lowered("Game", game, BLUE)
    } else if chat < game {
        lowered("Chat", chat, MAUVE)
    } else {
        Row::new("ChatMix", MAUVE, "Balanced")
    }
}

pub struct Headset {
    refresh: Arc<Sender<Wake>>,
}

impl Headset {
    fn refresh(&self) {
        let _ = self.refresh.send(Wake::Asked);
    }
}

impl Feature for Headset {
    const NAME: &'static str = "headset";

    type State = Refreshed<Reading>;

    type Event = ();

    fn start(feed: Feed<Refreshed<Reading>>) -> Self {
        let (refresh, requests) = mpsc::channel();
        let refresh = Arc::new(refresh);
        *lock(&WAKE) = Arc::downgrade(&refresh);
        feed.supervise(move |feed| {
            let ended = feed.poll(&requests, interval, reading, report);
            *lock(&LATEST) = None;
            ended
        });
        Self { refresh }
    }

    fn batteries(&self, state: &Refreshed<Reading>) -> Vec<Power> {
        let Reading::Present(battery) = &state.value else {
            return Vec::new();
        };
        battery
            .level
            .map(|level| Power {
                id: "headset".into(),
                glyph: "headset",
                name: battery.name.clone().into(),
                level,
                charging: battery.charging,
            })
            .into_iter()
            .collect()
    }
}

impl Surface for Headset {
    const DASHBOARD_ORDER: u8 = 40;

    const GLYPHS: &'static [super::GlyphSpec] = &[
        ("headset", &["headset"]),
        ("headset-refresh", &["refresh-cw"]),
    ];

    type Local = ();

    fn present(_: &str, state: &Refreshed<Reading>) -> bool {
        matches!(state.value, Reading::Present(_))
    }

    fn dashboard_opened(&self) -> Option<Box<dyn Any>> {
        Some(Box::new(watch()))
    }

    fn device_cards(&self, state: &Refreshed<Reading>, p: &PanelCx<'_>) -> Vec<Block> {
        let Reading::Present(battery) = &state.value else {
            return Vec::new();
        };
        let level_color = if battery.charging {
            GREEN
        } else {
            battery.level.map_or(OVERLAY2, super::battery::level_color)
        };
        let refresh = TrailButton {
            label: None,
            glyph: p.glyph("headset-refresh"),
            turned: false,
            tint: None,
            on_click: p.call(Headset::refresh),
        };
        let header = Item {
            id: "devices-headset".into(),
            lead: Some(Lead {
                mark: p.glyph("headset").map(|path| Mark::Glyph(path, MAUVE)),
                size: Some(16.0),
                whole: true,
                ..Default::default()
            }),
            title: battery.name.clone().into(),
            title_size: Some(TITLE_SIZE),
            trail: vec![Trail::Button(refresh)],
            ..Default::default()
        };
        let mut blocks = vec![
            Block::Item(header, Vec::new()),
            panels::battery_bar(
                "devices-headset-battery",
                if battery.charging { "Charging" } else { "" },
                battery.level,
                level_color,
            ),
        ];
        if let Some(value) = battery.chatmix.filter(|value| (0..=128).contains(value)) {
            let (game, chat) = chatmix(value);
            let bar = |id: &str, label: &str, share: f32, color: u32| {
                let item = Item {
                    id: id.into(),
                    title: label.into(),
                    trail: vec![Trail::Text(
                        format!("{:.0}%", (share * 100.0).round()).into(),
                        TEXT,
                    )],
                    ..Default::default()
                };
                Block::Item(
                    item,
                    vec![Block::Slider(Slider {
                        thin: false,
                        bars: None,
                        value: share,
                        color,
                        signal: None,
                        on_change: None,
                        label: None,
                    })],
                )
            };
            blocks.push(Block::grid(
                2,
                vec![
                    bar("devices-chatmix-game", "Game", game, BLUE),
                    bar("devices-chatmix-chat", "Chat", chat, MAUVE),
                ],
            ));
        }
        vec![Block::Card(None, card::Size::Medium, blocks)]
    }

    fn widget(
        &self,
        _: &str,
        state: &Refreshed<Reading>,
        w: &mut WidgetCx<'_>,
    ) -> Option<BarWidget> {
        let Reading::Present(battery) = &state.value else {
            return None;
        };
        // A headset that does not say how full it is still shows, without a level.
        let gauge = match self.batteries(state).pop() {
            Some(power) => w.battery(&power, state.refreshing),
            None => w.gauge(Gauge {
                glyph: w.glyph("headset"),
                glyph_color: if battery.charging { GREEN } else { TEXT },
                busy: state.refreshing,
                level: None,
                level_color: OVERLAY2,
            }),
        };
        Some(
            gauge
                .tooltip(tip(battery).glyph(w.glyph("headset"), TEAL))
                .on_click(w.toggle(Panel::Dashboard))
                .on_right(w.call(Headset::refresh)),
        )
    }
}

#[cfg(test)]
#[path = "headset_test.rs"]
mod tests;
