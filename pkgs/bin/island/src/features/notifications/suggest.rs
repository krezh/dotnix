use std::time::{Duration, SystemTime};

use super::{notification::Notification, state::State};
use crate::{features::Suggestion, theme::YELLOW};

/// How long the newest notification still counts as going on.
const RECENT: Duration = Duration::from_secs(30 * 60);

/// The newest notification from an app, while it is recent and neither notifications nor its app
/// are private. `hidden` is the same check the cards use.
pub(super) fn newest(
    state: &State,
    now: SystemTime,
    hidden: impl Fn(&Notification) -> bool,
) -> Option<Suggestion> {
    if state.private || state.locked {
        return None;
    }
    let newest = &state.history.first()?.notification;
    if hidden(newest) {
        return None;
    }
    let age = now.duration_since(newest.received).unwrap_or_default();
    if age > RECENT || newest.posted.is_some() || newest.summary.trim().is_empty() {
        return None;
    }
    let app = if newest.app.trim().is_empty() {
        "Notification".to_owned()
    } else {
        format!("Notification · {}", newest.app.trim())
    };
    let summary = newest.summary.trim();
    let about = format!("a notification from {}: “{summary}”", newest.app.trim());
    Some(Suggestion {
        app: newest.app.trim().to_owned(),
        glyph: "tab-notifications",
        tint: YELLOW,
        from: app,
        about,
        question: format!("What does this mean: “{summary}”"),
    })
}

#[cfg(test)]
#[path = "suggest_test.rs"]
mod tests;
