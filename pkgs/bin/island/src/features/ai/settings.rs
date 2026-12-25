use std::collections::{HashMap, HashSet};

use serde::Deserialize;

use super::{
    chat::conversation::{EFFORTS, MODELS},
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
    pub(super) refresh_minutes: u64,
    pub(super) widget: Widget,
    pub(super) alerts: Alerts,
    pub(super) sessions: Sessions,
    pub(super) chat: Chat,
    pub(in crate::features::ai) claude: ClaudeSettings,
    pub(in crate::features::ai) agy: AgySettings,
    pub(in crate::features::ai) omp: OmpSettings,
}

impl Settings {
    pub(in crate::features::ai) fn is_limit_disabled(
        &self,
        source: Source,
        provider_id: &str,
        limit_id: &str,
    ) -> bool {
        match source {
            Source::Claude => self.claude.disabled_limits.contains(limit_id),
            Source::Agy => self.agy.disabled_limits.contains(limit_id),
            Source::Omp => self
                .omp
                .disabled_limits
                .get(provider_id)
                .is_some_and(|limits| limits.contains(limit_id)),
        }
    }

    pub(in crate::features::ai) fn command(&self, source: Source) -> &str {
        match source {
            Source::Claude => &self.claude.command,
            Source::Agy => &self.agy.command,
            Source::Omp => &self.omp.command,
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub(in crate::features::ai) struct ClaudeSettings {
    pub(in crate::features::ai) command: String,
    pub(in crate::features::ai) disabled_limits: HashSet<String>,
    pub(in crate::features::ai) permissions: ClaudePermissions,
}

impl Default for ClaudeSettings {
    fn default() -> Self {
        Self {
            command: "claude".to_owned(),
            disabled_limits: HashSet::new(),
            permissions: ClaudePermissions::default(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub(in crate::features::ai) struct AgySettings {
    pub(in crate::features::ai) command: String,
    pub(in crate::features::ai) disabled_limits: HashSet<String>,
    pub(in crate::features::ai) permissions: AgyPermissions,
}

impl Default for AgySettings {
    fn default() -> Self {
        Self {
            command: "agy".to_owned(),
            disabled_limits: HashSet::new(),
            permissions: AgyPermissions::default(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub(in crate::features::ai) struct OmpSettings {
    pub(in crate::features::ai) command: String,
    pub(in crate::features::ai) disabled_limits: HashMap<String, HashSet<String>>,
}

impl Default for OmpSettings {
    fn default() -> Self {
        Self {
            command: "omp".to_owned(),
            disabled_limits: HashMap::new(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub(in crate::features::ai) struct ClaudePermissions {
    pub(in crate::features::ai) tools: Vec<String>,
    pub(in crate::features::ai) allow: Vec<String>,
    pub(in crate::features::ai) deny: Vec<String>,
}

impl Default for ClaudePermissions {
    fn default() -> Self {
        Self {
            tools: vec![
                "WebSearch".to_owned(),
                "WebFetch".to_owned(),
                "AskUserQuestion".to_owned(),
            ],
            allow: vec!["WebSearch".to_owned(), "WebFetch".to_owned()],
            deny: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub(in crate::features::ai) enum AgyPermissionMode {
    #[default]
    RequestReview,
    ProceedInSandbox,
    AlwaysProceed,
    Strict,
}

impl AgyPermissionMode {
    pub(in crate::features::ai) fn as_str(self) -> &'static str {
        match self {
            Self::RequestReview => "request-review",
            Self::ProceedInSandbox => "proceed-in-sandbox",
            Self::AlwaysProceed => "always-proceed",
            Self::Strict => "strict",
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub(in crate::features::ai) struct AgyPermissions {
    pub(in crate::features::ai) mode: AgyPermissionMode,
    pub(in crate::features::ai) allow: Vec<String>,
    pub(in crate::features::ai) ask: Vec<String>,
    pub(in crate::features::ai) deny: Vec<String>,
}

impl Default for AgyPermissions {
    fn default() -> Self {
        Self {
            mode: AgyPermissionMode::RequestReview,
            allow: vec!["read_url(*)".to_owned()],
            ask: Vec::new(),
            deny: vec![
                "command(*)".to_owned(),
                "write_file(*)".to_owned(),
                "read_file(*)".to_owned(),
                "mcp(*)".to_owned(),
                "execute_url(*)".to_owned(),
                "download_url(*)".to_owned(),
            ],
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Chat {
    /// The model a new chat starts with.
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
            sources: vec![Source::Omp, Source::Claude, Source::Agy],
            refresh_minutes: 5,
            widget: Widget::default(),
            alerts: Alerts::default(),
            sessions: Sessions::default(),
            chat: Chat::default(),
            claude: ClaudeSettings::default(),
            agy: AgySettings::default(),
            omp: OmpSettings::default(),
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

#[derive(Clone, Debug, Deserialize, PartialEq)]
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
    let Some(model) = MODELS
        .iter()
        .find(|model| model.alias == settings.chat.model || model.slug == settings.chat.model)
    else {
        return Err(
            "chat.model must be haiku, sonnet, opus, hydrogen, helium, carbon, neon, agy-sonnet or agy-opus"
                .to_owned(),
        );
    };
    let Some(effort) = EFFORTS
        .iter()
        .position(|(_, level)| *level == settings.chat.effort)
    else {
        return Err("chat.effort must be low, medium, high, xhigh or max".to_owned());
    };
    if effort >= model.efforts {
        return Err(format!(
            "chat.effort {} is not supported by {}",
            settings.chat.effort, model.name
        ));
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
    if settings
        .chat
        .starters
        .iter()
        .any(|starter| starter.label.trim().is_empty() || starter.fill.trim().is_empty())
    {
        return Err("each of chat.starters must have a nonempty label and fill".to_owned());
    }
    for (name, command) in [
        ("claude.command", &settings.claude.command),
        ("agy.command", &settings.agy.command),
        ("omp.command", &settings.omp.command),
    ] {
        if command.trim().is_empty() {
            return Err(format!("{name} must not be empty"));
        }
    }
    for (name, entries) in [
        (
            "claude.permissions.tools",
            &settings.claude.permissions.tools,
        ),
        (
            "claude.permissions.allow",
            &settings.claude.permissions.allow,
        ),
        ("claude.permissions.deny", &settings.claude.permissions.deny),
        ("agy.permissions.allow", &settings.agy.permissions.allow),
        ("agy.permissions.ask", &settings.agy.permissions.ask),
        ("agy.permissions.deny", &settings.agy.permissions.deny),
    ] {
        if entries.iter().any(|entry| entry.trim().is_empty()) {
            return Err(format!("{name} entries must not be empty"));
        }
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

#[cfg(test)]
#[path = "settings_test.rs"]
mod tests;
