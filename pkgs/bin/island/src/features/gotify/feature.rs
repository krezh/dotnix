//! How island sees Gotify: its `/stream` worker, posting each message to the notification
//! center, and `island ctl gotify`.

use super::{
    commands,
    runtime::{self, Gotify},
    settings::Settings,
    state::State,
};
use crate::{
    control::{Command, Report, Row},
    features::{Feature, Feed, GlyphSpec, Reads, Surface, parse_settings},
};

impl Feature for Gotify {
    const NAME: &'static str = "gotify";

    const CONTROLS: &'static [Command] = commands::CONTROLS;

    type State = State;

    type Event = ();

    const SETTINGS: Reads = |section| parse_settings::<Settings>(section)?.check();

    fn start(feed: Feed<State>) -> Self {
        runtime::start(feed)
    }

    fn reload(&self, settings: Option<&toml::Value>) {
        self.reload(settings);
    }

    fn command(&self, state: &State, args: &[&str]) -> Report {
        self.handle_command(state, args)
    }

    fn status(&self, state: &State) -> Vec<Row> {
        commands::status(state)
    }
}

impl Surface for Gotify {
    /// Marks its messages in the notification center.
    const GLYPHS: &'static [GlyphSpec] = &[("notice-gotify", &["radio-tower"])];

    type Local = ();
}
