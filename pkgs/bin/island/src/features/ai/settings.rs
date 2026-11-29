use std::collections::{HashMap, HashSet};

use serde::Deserialize;

use super::{
    conversation::{EFFORTS, MODELS},
    state::Source,
};
use crate::features::parse_settings;

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(super) enum Display {
    #[default]
    Worst,
    Providers,
}

/// How Jelly, the Claude Code mascot, moves.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Mascot {
    Off,
    /// Blinks and looks about, and hops when something changes.
    #[default]
    Calm,
    /// Breathes, and bounces while Claude works.
    Lively,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Settings {
    pub(super) mascot: Mascot,
    pub(super) sources: Vec<Source>,
    pub(super) disabled_limits: HashMap<Source, HashMap<String, HashSet<String>>>,
    pub(super) refresh_minutes: u64,
    pub(super) widget: Widget,
    pub(super) alerts: Alerts,
    pub(super) sessions: Sessions,
    pub(super) chat: Chat,
    /// Claude Code that renews an expired login, by name on the PATH or as a full path. It runs
    /// unattended, so it must not wait for input.
    pub(super) renew_command: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Chat {
    /// Claude Code, by name on the PATH or as a full path.
    pub(super) command: String,
    /// The model a new chat starts with: haiku, sonnet or opus.
    pub(super) model: String,
    /// How hard a new chat thinks: low, medium, high, xhigh or max.
    pub(super) effort: String,
    /// Runs a command in a terminal, given it after these: where a chat continues.
    pub(super) terminal: Vec<String>,
    /// The starters island comes with show beside your own.
    pub(super) builtin_starters: bool,
    /// Your own ways to start, after the built-in ones.
    pub(super) starters: Vec<OwnStarter>,
    /// Apps never offered as suggestions, by window class or app name, in any case: the focused
    /// window, the player of what is playing, or the app a notification came from.
    pub(super) ignore_apps: Vec<String>,
    /// Let Haiku word the suggestions, which sends it what they are about: the focused window's
    /// title, the page or file it names, and the newest notification's app and summary. Off, they
    /// are worded on this machine and nothing leaves it until you ask.
    pub(super) word_suggestions: bool,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct OwnStarter {
    pub(super) label: String,
    /// A Lucide icon's name, such as `git-commit`.
    #[serde(default)]
    pub(super) glyph: Option<String>,
    /// What it puts in the field.
    pub(super) fill: String,
    /// Window classes it belongs to; it shows only while one of them is focused. Empty for always.
    #[serde(default)]
    pub(super) apps: Vec<String>,
}

impl Default for Chat {
    fn default() -> Self {
        Self {
            command: "claude".to_owned(),
            model: "haiku".to_owned(),
            effort: "low".to_owned(),
            terminal: vec!["xdg-terminal-exec".to_owned()],
            builtin_starters: true,
            starters: Vec::new(),
            ignore_apps: Vec::new(),
            word_suggestions: false,
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            mascot: Mascot::Calm,
            sources: vec![Source::Omp, Source::Claude],
            disabled_limits: HashMap::new(),
            refresh_minutes: 5,
            widget: Widget::default(),
            alerts: Alerts::default(),
            sessions: Sessions::default(),
            chat: Chat::default(),
            renew_command: "claude".to_owned(),
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Sessions {
    /// Follow Claude Code sessions and answer their requests.
    pub(super) enable: bool,
    /// How long a request waits for an answer before it goes back to the terminal; shorter than
    /// the hook's own timeout.
    pub(super) answer_seconds: u64,
}

impl Default for Sessions {
    fn default() -> Self {
        Self {
            enable: true,
            answer_seconds: 60,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Widget {
    pub(super) display: Display,
    pub(super) show_badge: bool,
}

impl Default for Widget {
    fn default() -> Self {
        Self {
            display: Display::Worst,
            show_badge: true,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Alerts {
    pub(super) notifications: bool,
    pub(super) high_usage_threshold: f64,
    pub(super) pace_alerts: bool,
}

impl Default for Alerts {
    fn default() -> Self {
        Self {
            notifications: true,
            high_usage_threshold: 75.0,
            pace_alerts: true,
        }
    }
}

pub(super) fn check(settings: &toml::Value) -> Result<(), String> {
    let settings: Settings = parse_settings(settings)?;
    if !(1..=60).contains(&settings.refresh_minutes) {
        return Err("refresh_minutes must be from 1 to 60".to_owned());
    }
    if !MODELS
        .iter()
        .any(|(_, alias)| *alias == settings.chat.model)
    {
        return Err("chat.model must be haiku, sonnet or opus".to_owned());
    }
    if !EFFORTS
        .iter()
        .any(|(_, level)| *level == settings.chat.effort)
    {
        return Err("chat.effort must be low, medium, high, xhigh or max".to_owned());
    }
    if settings
        .chat
        .terminal
        .first()
        .is_none_or(|program| program.trim().is_empty())
    {
        return Err(
            "chat.terminal must contain a nonempty program followed by optional arguments"
                .to_owned(),
        );
    }
    if settings.renew_command.trim().is_empty() {
        return Err("renew_command must not be empty".to_owned());
    }
    if settings
        .chat
        .starters
        .iter()
        .any(|starter| starter.label.trim().is_empty() || starter.fill.trim().is_empty())
    {
        return Err("each of chat.starters must have a nonempty label and fill".to_owned());
    }
    if !(5..=3600).contains(&settings.sessions.answer_seconds) {
        return Err("sessions.answer_seconds must be from 5 to 3600".to_owned());
    }
    if !(50.0..=99.0).contains(&settings.alerts.high_usage_threshold) {
        return Err("alerts.high_usage_threshold must be from 50 to 99".to_owned());
    }
    if settings
        .sources
        .iter()
        .enumerate()
        .any(|(index, source)| settings.sources[..index].contains(source))
    {
        return Err("sources must not contain duplicates".to_owned());
    }
    Ok(())
}
