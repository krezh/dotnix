use super::providers::{
    agy::settings::AgySettings, claude::settings::ClaudeSettings, codex::settings::CodexSettings,
};
use serde::{Deserialize, Deserializer};

use super::{
    chat::conversation::{EFFORTS, MODELS, effort_index, model_index},
    state::Source,
};
use crate::limits::{distinct, filled, program, read_as, within};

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
    #[serde(deserialize_with = "distinct")]
    pub(super) sources: Vec<Source>,
    #[serde(deserialize_with = "within::<1, 60, _, _>")]
    pub(super) refresh_minutes: u64,
    pub(super) widget: Widget,
    pub(super) alerts: Alerts,
    pub(super) sessions: Sessions,
    pub(super) chat: Chat,
    pub(in crate::features::ai) claude: ClaudeSettings,
    pub(in crate::features::ai) agy: AgySettings,
    pub(in crate::features::ai) codex: CodexSettings,
}

impl Settings {
    pub(in crate::features::ai) fn is_limit_disabled(
        &self,
        source: Source,
        limit_id: &str,
    ) -> bool {
        (source.info().settings)(self).1.contains(limit_id)
    }

    pub(in crate::features::ai) fn command(&self, source: Source) -> &str {
        (source.info().settings)(self).0
    }

    pub(super) fn check(&self) -> Result<(), String> {
        let model = &MODELS[self.chat.model];
        if self.chat.effort >= model.efforts {
            return Err(format!(
                "chat.effort {} is not supported by {}",
                EFFORTS[self.chat.effort].1, model.name
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Chat {
    /// The model a new chat starts with, written by its name and held by its place in [`MODELS`].
    #[serde(deserialize_with = "model")]
    pub(super) model: usize,
    /// How hard a new chat thinks: low, medium, high, xhigh or max, held by its place in
    /// [`EFFORTS`].
    #[serde(deserialize_with = "effort")]
    pub(super) effort: usize,
    /// Runs a command in a terminal, given it after these: where a chat continues.
    #[serde(deserialize_with = "program")]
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
    #[serde(deserialize_with = "filled")]
    pub(super) label: String,
    /// A Lucide icon's name, such as `git-commit`.
    #[serde(default)]
    pub(super) glyph: Option<String>,
    /// What it puts in the field.
    #[serde(deserialize_with = "filled")]
    pub(super) fill: String,
    /// Window classes it belongs to; it shows only while one of them is focused. Empty for always.
    #[serde(default)]
    pub(super) apps: Vec<String>,
}

impl Default for Chat {
    fn default() -> Self {
        Self {
            model: model_index("haiku").unwrap_or(0),
            effort: effort_index("low").unwrap_or(0),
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
            sources: Source::ALL.to_vec(),
            refresh_minutes: 5,
            widget: Widget::default(),
            alerts: Alerts::default(),
            sessions: Sessions::default(),
            chat: Chat::default(),
            claude: ClaudeSettings::default(),
            agy: AgySettings::default(),
            codex: CodexSettings::default(),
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
    #[serde(deserialize_with = "within::<5, 3600, _, _>")]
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

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Alerts {
    pub(super) notifications: bool,
    #[serde(deserialize_with = "within::<50, 99, _, _>")]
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

fn model<'de, D: Deserializer<'de>>(deserializer: D) -> Result<usize, D::Error> {
    read_as(deserializer, |name| {
        model_index(name).ok_or_else(|| {
            let choices: Vec<&str> = MODELS.iter().map(|model| model.alias).collect();
            format!("no model {name:?}; pick one of {}", choices.join(", "))
        })
    })
}

fn effort<'de, D: Deserializer<'de>>(deserializer: D) -> Result<usize, D::Error> {
    read_as(deserializer, |level| {
        effort_index(level).ok_or_else(|| {
            let choices = EFFORTS.map(|(_, level)| level);
            format!("no effort {level:?}; pick one of {}", choices.join(", "))
        })
    })
}

#[cfg(test)]
#[path = "settings_test.rs"]
mod tests;
