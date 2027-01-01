//! What the notification center is told when a download ends.

use super::{files::Kind, queue::Entry, runtime::Downloads, state::Stage};
use crate::{
    features::{
        Feature,
        notice::{self, Notice, NoticeAction, Origin, Post},
    },
    glyphs,
    panel::Mark,
    theme::RED,
    units,
};

const SOURCE: &str = "Downloads";
/// Clicking the notification.
pub const DEFAULT: &str = "default";
pub const OPEN: &str = "open";
pub const SHOW: &str = "show";
pub const RETRY: &str = "retry";
/// After a kind's icon in a mood, for one that failed.
const FAILED: &str = "!";

/// A file's name as the center reads it, which takes some marks for styling.
fn plain(name: &str) -> String {
    let mut text = String::with_capacity(name.len());
    for letter in name.chars() {
        if "\\*_~`|[]()<>#-".contains(letter) {
            text.push('\\');
        }
        text.push(letter);
    }
    text
}

/// The mark the center leads a download's notification with.
pub fn mark(mood: &str) -> Option<Mark> {
    let (icon, failed) = match mood.strip_suffix(FAILED) {
        Some(icon) => (icon, true),
        None => (mood, false),
    };
    let kind = Kind::ALL.into_iter().find(|kind| kind.icon() == icon)?;
    let tint = if failed { RED } else { kind.color() };
    Some(Mark::Glyph(glyphs::bundled(icon)?, tint))
}

fn notice(entry: &Entry) -> Option<Notice> {
    let action = |key: &str, label: &str, main: bool| NoticeAction {
        key: key.to_owned(),
        label: label.to_owned(),
        opens: None,
        main,
    };
    let icon = Kind::of(&entry.shown.name).icon();
    let (app, detail, mood, actions) = match &entry.shown.stage {
        Stage::Finished { .. } => (
            "Downloaded".to_owned(),
            Some(units::bytes(entry.shown.total)),
            icon.to_owned(),
            vec![
                action(DEFAULT, "Open", false),
                action(OPEN, "Open", true),
                action(SHOW, "Show in folder", false),
            ],
        ),
        Stage::Failed(_) => (
            entry.shown.line(0),
            None,
            format!("{icon}{FAILED}"),
            vec![action(RETRY, "Try again", false)],
        ),
        _ => return None,
    };
    let origin = Origin {
        feature: Downloads::NAME.to_owned(),
        source: SOURCE.to_owned(),
        key: entry.shown.id.to_string(),
    };
    Some(Notice {
        detail,
        lead: true,
        mood: Some(mood),
        actions,
        ..Notice::new(origin, app, plain(&entry.shown.name), "")
    })
}

pub fn tell(entry: &Entry) {
    if let Some(notice) = notice(entry) {
        notice::post(Post::Show(notice));
    }
}

#[cfg(test)]
#[path = "notices_test.rs"]
mod tests;
