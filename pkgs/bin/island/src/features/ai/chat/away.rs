//! The chat while nobody has it open: still answering, or answered and not yet seen, so a droplet
//! can say so until the chat is opened again.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Away {
    /// Open, or nothing has happened in it since it was last seen.
    #[default]
    Seen,
    /// Closed while a reply was on its way, which still is.
    Working,
    /// The reply came while it was closed.
    Done,
    /// The reply failed while it was closed.
    Failed,
}

impl Away {
    /// What it is after `was`, with a reply on its way while `busy`, the last one having `failed`,
    /// and the chat open somewhere while `watched`.
    pub fn next(self, busy: bool, failed: bool, watched: bool) -> Self {
        match (self, watched, busy) {
            (_, true, _) => Self::Seen,
            (_, false, true) => Self::Working,
            (Self::Working, false, false) if failed => Self::Failed,
            (Self::Working, false, false) => Self::Done,
            (kept, false, false) => kept,
        }
    }

    /// Something in it waits to be seen.
    pub fn waits(self) -> bool {
        self != Self::Seen
    }
}

#[cfg(test)]
#[path = "away_test.rs"]
mod tests;
