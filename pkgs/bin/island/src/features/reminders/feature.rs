use super::{commands, runtime::Reminders};
use crate::{
    control::{Command, Reply},
    features::{Feature, Feed, Surface},
};

impl Feature for Reminders {
    const NAME: &'static str = "reminders";
    const CONTROLS: &'static [Command] = commands::CONTROLS;

    type State = ();
    type Event = ();

    fn start(feed: Feed<()>) -> Self {
        Self::start(feed)
    }

    fn reply(&self, _: &(), args: &[&str]) -> Reply {
        self.request(args)
    }
}

impl Surface for Reminders {
    type Local = ();

    fn present(_: &str, _: &()) -> bool {
        false
    }
}
