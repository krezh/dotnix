use std::{cell::Cell, collections::BTreeMap};

use super::{settings, track::Track};
use crate::{
    bar_widget::{BarWidget, Emphasis, Frame, Part, notches},
    compositor,
    features::{Feature, Feed, IslandInfo, Surface, WidgetCx, settings_of},
    rim::Rim,
    supervisor,
};

pub struct Workspaces {
    /// Scrolled over the bar so far, short of a whole notch.
    scrolled: Cell<f32>,
    feed: Feed<BTreeMap<String, u32>>,
}

impl Feature for Workspaces {
    const NAME: &'static str = "workspaces";

    /// Each special workspace's color, by its name.
    type State = BTreeMap<String, u32>;

    type Event = ();

    fn start(feed: Feed<Self::State>) -> Self {
        let settings: settings::Settings = feed.settings();
        feed.publish(settings.colors());
        Self {
            scrolled: Cell::new(0.0),
            feed,
        }
    }

    fn reload(&self, settings: Option<&toml::Value>) {
        let settings: settings::Settings = settings_of(settings);
        self.feed.publish(settings.colors());
    }

    fn check_settings(settings: &toml::Value) -> Result<(), String> {
        settings::check(settings)
    }
}

impl Surface for Workspaces {
    type Local = Track;

    fn sync_local(colors: &Self::State, track: &mut Track, island: &IslandInfo<'_>, animate: bool) {
        track.update(island.monitor, colors, animate);
    }

    /// The name of the special workspace open over this island's monitor.
    fn present_on(_: &str, _: &Self::State, track: &Track) -> bool {
        track.special_open()
    }

    fn widget(&self, _: &str, _: &Self::State, w: &mut WidgetCx<'_>) -> Option<BarWidget> {
        let (label, color) = w.local::<Track>()?.special_label()?;
        Some(
            BarWidget::new(Frame::Row)
                .padding(w.padding())
                .part(Part::text(label.to_owned(), Emphasis::Label))
                .color(color),
        )
    }

    fn rims(_: &Self::State, track: &Track) -> Vec<Rim> {
        track.rim().into_iter().chain(track.top_rim()).collect()
    }

    fn rim_scrolled(&self, delta: f32) {
        let steps = notches(&self.scrolled, delta);
        if steps != 0
            && let Some(backend) = compositor::backend()
        {
            supervisor::spawn("island-workspace-focus", move || {
                backend.focus_relative(-steps)
            });
        }
    }
}
