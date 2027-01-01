//! How island sees the clock: the time in the bar, the Calendar tab with events from ICS feeds,
//! reminders in the notification center, and the Upcoming card on the dashboard.

use std::sync::Arc;

use super::{
    keys, overview, panel,
    runtime::{self, Clock},
    settings::Settings,
    state::State,
    view::{self, View},
    widget,
};
use crate::{
    bar_widget::BarWidget,
    features::{
        Dashboard, Feature, Feed, GlyphSpec, IslandInfo, Outcome, PanelCx, Reads, Surface,
        WidgetCx, parse_settings,
    },
    key::Key,
    panel::PanelView,
    time,
};

impl Feature for Clock {
    const NAME: &'static str = "clock";

    type State = State;

    type Event = ();

    const SETTINGS: Reads = |section| parse_settings::<Settings>(section)?.check();

    fn start(feed: Feed<State>) -> Self {
        runtime::start(feed)
    }

    fn reload(&self, settings: Option<&toml::Value>) {
        self.reload(settings);
    }

    fn initial() -> State {
        State {
            minute: time::now().div_euclid(60),
            calendar: Arc::default(),
        }
    }
}

impl Surface for Clock {
    const PANEL: Option<&'static str> = Some(view::PANEL);

    const TAB: Option<(&'static str, u8)> = Some(("Calendar", 1));

    const DASHBOARD_ORDER: u8 = 20;

    const GLYPHS: &'static [GlyphSpec] = &[
        ("tab-calendar", &["calendar"]),
        ("calendar-event", &["calendar-clock"]),
        ("calendar-day", &["calendar-days"]),
        ("calendar-declined", &["calendar-x"]),
        ("calendar-repeats", &["repeat"]),
        ("calendar-organizer", &["user"]),
        ("calendar-guests", &["users"]),
        ("calendar-files", &["paperclip"]),
        ("calendar-sync", &["refresh-cw"]),
        ("calendar-add", &["plus"]),
        ("calendar-join", &["video"]),
        ("calendar-link", &["external-link"]),
        ("calendar-copy", &["copy"]),
        ("calendar-maps", &["map-pin"]),
        ("calendar-offline", &["cloud-off"]),
        ("calendar-error", &["circle-alert"]),
        ("calendar-none", &["calendar-plus"]),
        ("calendar-free", &["calendar-check"]),
        ("calendar-waiting", &["hourglass"]),
        ("calendar-search", &["search"]),
        ("calendar-clear", &["x"]),
        // Marks its reminders in the notification center.
        ("notice-clock", &["calendar"]),
    ];

    const VIEWS: &'static [&'static str] = &["events", "calendars"];

    const KEYBOARD: bool = true;

    type Local = View;

    fn sync_local(state: &State, view: &mut View, _island: &IslandInfo<'_>, animate: bool) {
        view.sync(state, animate);
    }

    fn widget(&self, _: &str, state: &State, w: &mut WidgetCx<'_>) -> Option<BarWidget> {
        widget::widget(state, w)
    }

    fn panel<'a>(&self, state: &State, p: &PanelCx<'a>) -> Option<PanelView> {
        panel::panel(state, p)
    }

    fn dashboard(&self, state: &State, p: &PanelCx<'_>) -> Dashboard {
        Dashboard {
            cards: overview::cards(state, p),
            ..Dashboard::default()
        }
    }

    fn key(&self, state: &State, view: &mut View, key: &Key) -> Outcome {
        keys::press(self, state, view, key)
    }
}
