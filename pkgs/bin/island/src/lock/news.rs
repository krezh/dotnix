//! What happens elsewhere while the screen is locked: the bars change, notifications arrive, the
//! machine wakes, or something asked for cannot be done.

use std::sync::{Arc, mpsc};

use futures::channel::mpsc::UnboundedSender;

use super::item::Item;
use crate::{
    control::Shown,
    features::session::{Action, allowed, logind},
    portrait::{Portrait, Sitter, Wanted},
    profile, supervisor,
};

pub enum News {
    Bars(Vec<Portrait>),
    Missed(u64),
    /// Something asked for could not be done, and why.
    Refused(String),
    Unlock,
    /// The machine is about to sleep.
    Sleeping,
    Woke,
}

/// As the bars will look once they are back.
const RESTED: Wanted = Wanted {
    picture: false,
    rested: true,
};

fn missed(island: &Sitter) -> u64 {
    let report = island.ask(&["dnd"]).unwrap_or_default();
    report
        .rows
        .iter()
        .find_map(|row| match row.value {
            Shown::Count(count) if row.label == "Missed" => Some(count),
            _ => None,
        })
        .unwrap_or(0)
}

/// Tells of what the running island shows, as it changes.
pub fn follow(island: Arc<Sitter>, news: UnboundedSender<News>) {
    supervisor::spawn("island-lock-bars", move || {
        let (changed, changes) = mpsc::channel();
        if let Err(error) = island.follow(changed) {
            tracing::warn!("cannot hear the bars change: {error}");
        }
        let _ = news.unbounded_send(News::Missed(missed(&island)));
        while changes.recv().is_ok() {
            // Several often change at once.
            while changes.try_recv().is_ok() {}
            let told = news.unbounded_send(News::Missed(missed(&island))).is_ok()
                && news.unbounded_send(News::Bars(island.look(RESTED))).is_ok();
            if !told {
                return;
            }
        }
    });
}

/// Asks how the bars look for going back to, with a picture.
pub fn refresh(island: Arc<Sitter>, news: UnboundedSender<News>) {
    supervisor::spawn("island-lock-back", move || {
        let bars = island.look(Wanted {
            picture: true,
            ..RESTED
        });
        let _ = news.unbounded_send(News::Bars(bars));
    });
}

/// Does what a button at the bottom says, telling if it cannot.
pub fn act(item: Item, news: UnboundedSender<News>) {
    let action = match item {
        Item::Suspend => Action::Suspend,
        Item::Restart => Action::Reboot,
        Item::Power => Action::Shutdown,
        _ => return,
    };
    if profile::preview() {
        let refused = format!("{} does nothing in a preview", action.label());
        let _ = news.unbounded_send(News::Refused(refused));
        return;
    }
    supervisor::spawn("island-lock-power", move || {
        let done = allowed(action).and_then(|()| {
            logind(action).map_err(|error| format!("{} failed: {error}", action.label()))
        });
        if let Err(reason) = done {
            let _ = news.unbounded_send(News::Refused(reason));
        }
    });
}
