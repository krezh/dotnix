use std::sync::Arc;

use super::{chime::Sound, history::Earlier, notification::Notification};
use crate::features::notice::{Post, Trouble};

pub enum Event {
    /// New, or in place of one the app sent before.
    Show {
        notification: Notification,
        /// Its app asked for no sound, such as when it plays its own.
        silent: bool,
    },
    Close(u32),
    Locked(bool),
    Clear,
    /// Timed out on one island; once no island shows it, it waits in the missed list, or its app
    /// hears of it when transient.
    Expired(Notification),
    /// Dismissed or acted on, on one island; it goes from the others.
    Withdrawn(u32),
    History(Vec<Earlier>),
    /// From a feature, rather than over D-Bus.
    Posted(Post),
}

#[derive(Clone, Default)]
pub struct State {
    pub(super) missed: Arc<Vec<Notification>>,
    /// This session's included.
    pub(super) history: Arc<Vec<Earlier>>,
    pub(super) dnd: bool,
    pub(super) private: bool,
    pub(super) locked: bool,
    pub(super) chime: Sound,
    /// Each feature that cannot deliver now, and why.
    pub(super) troubles: Arc<Vec<(String, Trouble)>>,
    /// Counts every change, so comparing two states does not compare every notification.
    pub(super) version: u64,
}

impl PartialEq for State {
    fn eq(&self, other: &Self) -> bool {
        self.version == other.version
    }
}
