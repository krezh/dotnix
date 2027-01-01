//! The computer's own battery: on the dashboard and in its low alerts with every other battery,
//! and a droplet of its own while it runs low.

use std::{
    fs,
    path::Path,
    sync::mpsc::{self, Sender},
    time::Duration,
};

use tracing::{debug, info};

use super::{Battery, Feature, Feed, GlyphSpec, Refreshed, Surface, Wake, WidgetCx};
use crate::{
    bar_widget::{BarWidget, Emphasis, Part},
    stage::Panel,
    theme::CRITICAL,
    tooltip::{Row, Tooltip},
};

const INTERVAL: Duration = Duration::from_secs(60);
const SUPPLIES: &str = "/sys/class/power_supply";
/// How far it drains before its droplet resting over a fullscreen window opens again, in percent.
const NEWS_STEP: u8 = 5;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Charge {
    /// 0 to 100, over all its batteries.
    pub level: u8,
    pub charging: bool,
}

fn read_trimmed(path: &Path) -> Option<String> {
    fs::read_to_string(path)
        .ok()
        .map(|text| text.trim().to_owned())
}

/// The computer's own batteries under `root`, as one: their mean level, charging while any is.
/// A device's battery, such as a mouse's, is in the same place, with its scope set to Device.
pub(crate) fn charge(root: &Path) -> Option<Charge> {
    let mut levels = Vec::new();
    let mut charging = false;
    for entry in fs::read_dir(root).ok()?.flatten() {
        let path = entry.path();
        if read_trimmed(&path.join("type")).as_deref() != Some("Battery")
            || read_trimmed(&path.join("scope")).as_deref() == Some("Device")
        {
            continue;
        }
        let Some(level) = read_trimmed(&path.join("capacity")).and_then(|text| text.parse().ok())
        else {
            continue;
        };
        levels.push(u32::min(level, 100));
        charging |= matches!(
            read_trimmed(&path.join("status")).as_deref(),
            Some("Charging" | "Full" | "Not charging")
        );
    }
    let count = u32::try_from(levels.len())
        .ok()
        .filter(|count| *count > 0)?;
    let level = u8::try_from(levels.iter().sum::<u32>() / count).unwrap_or(100);
    Some(Charge { level, charging })
}

/// The battery as the dashboard and the low alerts take it.
fn battery(charge: Charge) -> Battery {
    Battery {
        id: "power".into(),
        glyph: "power",
        name: "Battery".into(),
        level: charge.level,
        charging: charge.charging,
    }
}

pub struct Power {
    refresh: Sender<Wake>,
}

impl Feature for Power {
    const NAME: &'static str = "power";

    type State = Refreshed<Option<Charge>>;

    type Event = ();

    fn start(feed: Feed<Refreshed<Option<Charge>>>) -> Self {
        let (refresh, requests) = mpsc::channel();
        let read = || charge(Path::new(SUPPLIES));
        let report = |charge: &Option<Charge>| match charge {
            Some(charge) => info!(level = charge.level, charging = charge.charging, "battery"),
            None => debug!("no battery of the computer's own"),
        };
        feed.supervise(move |feed| feed.poll(&requests, || INTERVAL, read, report));
        Self { refresh }
    }

    fn batteries(&self, state: &Refreshed<Option<Charge>>) -> Vec<Battery> {
        state.value.map(battery).into_iter().collect()
    }
}

impl Power {
    fn refresh(&self) {
        let _ = self.refresh.send(Wake::Asked);
    }
}

impl Surface for Power {
    const GLYPHS: &'static [GlyphSpec] =
        &[("power", &["laptop"]), ("battery-low", &["battery-low"])];

    type Local = ();

    /// Only while it runs low.
    fn present(_: &str, state: &Refreshed<Option<Charge>>) -> bool {
        state.value.is_some_and(|charge| battery(charge).low())
    }

    fn widget(
        &self,
        _: &str,
        state: &Refreshed<Option<Charge>>,
        w: &mut WidgetCx<'_>,
    ) -> Option<BarWidget> {
        let battery = self.batteries(state).pop().filter(Battery::low)?;
        let level = battery.level;
        Some(
            w.battery(&battery, state.refreshing)
                .tooltip(
                    Tooltip::fact(
                        Row::new("Battery", CRITICAL, format!("{} left", battery.percent()))
                            .tinted()
                            .pill("Low", CRITICAL),
                    )
                    .glyph(w.glyph("battery-low"), CRITICAL),
                )
                .part(Part::text(battery.percent(), Emphasis::Label))
                .says(level / NEWS_STEP)
                .on_click(w.toggle(Panel::Dashboard))
                .on_right(w.call(Power::refresh))
                .droplet(),
        )
    }
}

#[cfg(test)]
#[path = "power_test.rs"]
mod tests;
