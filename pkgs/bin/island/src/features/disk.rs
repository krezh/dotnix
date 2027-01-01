//! Free space on the disks island watches, and a droplet of its own while any runs low.

use std::{
    collections::HashSet,
    os::unix::fs::MetadataExt,
    sync::{
        Arc, Mutex,
        mpsc::{self, Sender},
    },
    time::Duration,
};

use serde::Deserialize;
use tracing::{debug, info};

use super::{Current, Feature, Feed, GlyphSpec, Reads, Refreshed, Surface, Wake, WidgetCx, reads};
use crate::{
    bar_widget::{BarWidget, Emphasis, Part},
    features::system::System,
    limits::at_least,
    sync::lock,
    sys,
    theme::CRITICAL,
    tooltip::{Row, Tooltip},
    units,
};

const INTERVAL: Duration = Duration::from_secs(60);
const GIB: f64 = (1u64 << 30) as f64;

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Settings {
    /// Mount points watched for free space; empty watches every mounted disk except `/boot`.
    paths: Vec<String>,
    /// Below this much free space, in GiB, a droplet says so.
    #[serde(deserialize_with = "at_least::<0, _, _>")]
    low_gib: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            paths: Vec::new(),
            low_gib: 10.0,
        }
    }
}

/// The disk with the least free space, while it has less than enough.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Low {
    pub mount: String,
    pub free: u64,
}

/// What a snooze is measured against: the free space the last reading found, and how much there
/// was when the droplet was last hidden.
#[derive(Default)]
struct Snooze {
    free: Option<u64>,
    at: Option<u64>,
}

/// The droplet for the disk with the least free space of `readings` (mount, free), once it is
/// under `low` bytes, and the snooze to keep. A snooze taken at some free space holds until there
/// is half as much free, and is dropped once no disk is low.
pub(crate) fn judge(
    readings: &[(String, u64)],
    low: u64,
    snoozed: Option<u64>,
) -> (Option<Low>, Option<u64>) {
    let Some((mount, free)) = readings
        .iter()
        .filter(|(_, free)| *free < low)
        .min_by_key(|(_, free)| *free)
    else {
        return (None, None);
    };
    match snoozed {
        Some(at) if free.saturating_mul(2) > at => (None, snoozed),
        _ => (
            Some(Low {
                mount: mount.clone(),
                free: *free,
            }),
            None,
        ),
    }
}

/// Free bytes on each filesystem behind `paths`, by the first path that reaches it.
fn free_space(paths: &[String]) -> Vec<(String, u64)> {
    let discovered;
    let watched: &[String] = if paths.is_empty() {
        discovered = sys::disk_mounts();
        &discovered
    } else {
        paths
    };
    let mut seen = HashSet::new();
    watched
        .iter()
        .filter(|path| std::fs::metadata(path).is_ok_and(|metadata| seen.insert(metadata.dev())))
        .filter_map(|path| {
            let (used, total) = sys::statvfs(path)?;
            Some((path.clone(), total.saturating_sub(used)))
        })
        .collect()
}

pub struct Disk {
    refresh: Sender<Wake>,
    snooze: Arc<Mutex<Snooze>>,
    settings: Current<Settings>,
}

impl Disk {
    /// Hides the droplet until the disk has half as much free space as now.
    fn snooze(&self) {
        let mut snooze = lock(&self.snooze);
        snooze.at = snooze.free;
        info!(free = ?snooze.at, "disk warning snoozed");
        drop(snooze);
        let _ = self.refresh.send(Wake::Retimed);
    }
}

impl Feature for Disk {
    const NAME: &'static str = "disk";

    type State = Refreshed<Option<Low>>;

    type Event = ();

    const SETTINGS: Reads = reads::<Settings>;

    fn start(feed: Feed<Refreshed<Option<Low>>>) -> Self {
        let settings: Current<Settings> = feed.current();
        let latest = settings.clone();
        let (refresh, requests) = mpsc::channel();
        let snooze = Arc::new(Mutex::new(Snooze::default()));
        let shared = snooze.clone();
        let read = move || {
            let settings = latest.get();
            let low = (settings.low_gib.max(0.0) * GIB) as u64;
            let readings = free_space(&settings.paths);
            let mut snooze = lock(&shared);
            let (shown, kept) = judge(&readings, low, snooze.at);
            snooze.free = readings.iter().map(|(_, free)| *free).min();
            snooze.at = kept;
            shown
        };
        let report = |low: &Option<Low>| match low {
            Some(low) => info!(mount = low.mount, free = low.free, "disk running low"),
            None => debug!("no disk running low"),
        };
        feed.supervise(move |feed| feed.poll(&requests, || INTERVAL, &read, report));
        Self {
            refresh,
            snooze,
            settings,
        }
    }

    fn reload(&self, settings: Option<&toml::Value>) {
        self.settings.set(settings);
        let _ = self.refresh.send(Wake::Retimed);
    }
}

impl Surface for Disk {
    const GLYPHS: &'static [GlyphSpec] = &[("disk", &["hard-drive"])];

    type Local = ();

    fn present(_: &str, state: &Refreshed<Option<Low>>) -> bool {
        state.value.is_some()
    }

    fn widget(
        &self,
        _: &str,
        state: &Refreshed<Option<Low>>,
        w: &mut WidgetCx<'_>,
    ) -> Option<BarWidget> {
        let low = state.value.as_ref()?;
        let free = units::bytes(low.free);
        Some(
            w.compact()
                .color(CRITICAL)
                .tooltip(
                    Tooltip::fact(
                        Row::new(low.mount.clone(), CRITICAL, format!("{free} free"))
                            .tinted()
                            .pill("Low", CRITICAL),
                    )
                    .glyph(w.glyph("disk"), CRITICAL),
                )
                .glyph(w.glyph("disk"), CRITICAL)
                .part(Part::text(free, Emphasis::Label))
                .on_click(w.toggle(System::panel_handle()))
                .on_right(w.call(Disk::snooze))
                .droplet(),
        )
    }
}

#[cfg(test)]
#[path = "disk_test.rs"]
mod tests;
