use std::time::{Duration, SystemTime};

use super::state::State;
use crate::{features::Suggestion, theme::YELLOW};

/// How long the newest notification still counts as going on.
const RECENT: Duration = Duration::from_secs(30 * 60);

/// The newest notification from an app, while it is recent and notifications are not private.
pub(super) fn newest(state: &State, now: SystemTime) -> Option<Suggestion> {
    if state.private || state.locked {
        return None;
    }
    let newest = &state.history.first()?.notification;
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
    let body = newest.body.trim();
    let about = if body.is_empty() {
        format!("a notification from {}: “{summary}”", newest.app.trim())
    } else {
        format!("a notification from {}: “{summary}”, saying “{body}”", newest.app.trim())
    };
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
