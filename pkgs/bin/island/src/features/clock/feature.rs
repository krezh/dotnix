//! How island sees the clock: the time in the bar, the Calendar tab with events from ICS feeds,
//! reminders in the notification center, and the Upcoming card on the dashboard.

use std::sync::Arc;

use super::{
    overview, panel,
    runtime::{self, Clock, Request},
    settings,
    state::State,
    view::{Field, Page, View},
    widget,
};
use crate::{
    bar_widget::BarWidget,
    components::input::{self, Edit},
    features::{
        Dashboard, Feature, Feed, GlyphSpec, IslandInfo, Outcome, PanelCx, Surface, WidgetCx,
    },
    key::Key,
    panel::PanelView,
    time,
};

impl Feature for Clock {
    const NAME: &'static str = "clock";

    type State = State;

    type Event = ();

    fn start(feed: Feed<State>) -> Self {
        runtime::start(feed)
    }

    fn check_settings(settings: &toml::Value) -> Result<(), String> {
        settings::check(settings)
    }

    fn initial() -> State {
        State {
            minute: time::now().div_euclid(60),
            calendar: Arc::default(),
        }
    }
}

impl Surface for Clock {
    const PANEL: Option<&'static str> = Some("calendar");

    const TAB: Option<(&'static str, u8)> = Some(("Calendar", 1));

    const DASHBOARD_ORDER: u8 = 20;

    const GLYPHS: &'static [GlyphSpec] = &[
        ("tab-calendar", &["calendar"]),
        ("calendar-event", &["calendar-clock"]),
        ("calendar-day", &["calendar-days"]),
        ("calendar-sync", &["refresh-cw"]),
        ("calendar-add", &["plus"]),
        ("calendar-join", &["video"]),
        ("calendar-copy", &["copy"]),
        ("calendar-maps", &["map-pin"]),
        ("calendar-remind", &["bell-ring"]),
        ("calendar-offline", &["cloud-off"]),
        ("calendar-error", &["circle-alert"]),
        ("calendar-none", &["calendar-plus"]),
        ("calendar-free", &["calendar-check"]),
        ("calendar-waiting", &["hourglass"]),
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
        if view.page != Page::Calendars || view.field == Field::None {
            return if key.name == "escape" {
                Outcome::Close
            } else {
                Outcome::Open
            };
        }
        if key.control && key.name == "v" {
            self.send(Request::Paste);
            return Outcome::Open;
        }
        if key.name == "tab" {
            view.field = match view.field {
                Field::Link => Field::Name,
                _ => Field::Link,
            };
            return Outcome::Open;
        }
        let text = match view.field {
            Field::Link => &mut view.link,
            Field::Name => &mut view.name,
            Field::None => return Outcome::Open,
        };
        match input::edit(text, key) {
            Edit::Cancel => view.field = Field::None,
            Edit::Send => {
                if !view.link.trim().is_empty() && !state.calendar.adding.busy {
                    self.send(Request::Add {
                        link: view.link.clone(),
                        name: view.name.clone(),
                        color: view.new_color(state.calendar.calendars.len()),
                    });
                }
            }
            Edit::Changed => {
                if view.field == Field::Link {
                    view.link.retain(|char| char != '\n');
                }
                view.name = view.name.replace('\n', " ");
            }
            Edit::Ignored => {}
        }
        Outcome::Open
    }
}
