use tracing::warn;
use zbus::Connection;

use super::{
    settings::Settings,
    state::{By, State},
    view, worker,
};
use crate::{
    control::{Command, Group, Report, Row, Shown, Takes},
    features::{Feature, Feed, Surface, parse_settings},
    profile, units,
};

/// Minds the session going idle: the screensaver, the lock, the screens going off and suspending,
/// unless something keeps it awake.
pub struct Idle {
    /// Answers apps asking the screen to stay awake, for as long as it is kept.
    _served: Option<Connection>,
}

fn rows(state: &State) -> Vec<Row> {
    if !state.minding {
        return vec![Row::new("Idle", Shown::Text("not minded".to_owned()))];
    }
    let mut rows: Vec<Row> = state
        .steps
        .iter()
        .map(|(step, after)| {
            Row::new(
                step.label(),
                Shown::Text(format!("after {}", units::running(after.as_secs()))),
            )
        })
        .collect();
    rows.push(Row::new(
        "Kept awake",
        Shown::Switch(!state.awake.is_empty()),
    ));
    rows.extend(state.awake.iter().map(|awake| {
        let by = match awake.by {
            By::App => "app",
            By::System => "system",
            By::Island => "island",
        };
        Row::new(awake.who.clone(), Shown::Text(awake.why.clone())).detail(by)
    }));
    if let Some(unheard) = &state.unheard {
        rows.push(Row::new("Apps", Shown::Text(unheard.clone())));
    }
    rows
}

impl Feature for Idle {
    const NAME: &'static str = "idle";

    const CONTROLS: &'static [Command] = &[Command {
        name: "idle",
        about: "Show what happens as the session goes idle, and what keeps it awake",
        group: Group::System,
        takes: Takes::Nothing,
        examples: &["island ctl idle"],
    }];

    type State = State;

    type Event = ();

    fn start(feed: Feed<State>) -> Self {
        let settings: Settings = feed.settings();
        if profile::preview() || !settings.enable {
            feed.publish(State::default());
            return Self { _served: None };
        }
        match worker::start(feed.clone(), &settings) {
            Ok(served) => Self {
                _served: Some(served),
            },
            Err(error) => {
                warn!("cannot mind the session going idle: {error}");
                feed.publish(State::default());
                Self { _served: None }
            }
        }
    }

    fn check_settings(settings: &toml::Value) -> Result<(), String> {
        parse_settings::<Settings>(settings).map(drop)
    }

    fn command(&self, state: &State, args: &[&str]) -> Report {
        if args.len() != 1 {
            return Report::default();
        }
        Report::shows(rows(state)).laid_out(view::lines(state))
    }

    fn status(&self, state: &State) -> Vec<Row> {
        if state.awake.is_empty() {
            return Vec::new();
        }
        let who: Vec<&str> = state
            .awake
            .iter()
            .map(|awake| view::short(&awake.who))
            .collect();
        vec![Row::new("Kept awake", Shown::Text(who.join(", ")))]
    }
}

impl Surface for Idle {
    type Local = ();

    fn present(_: &str, _: &State) -> bool {
        false
    }
}
