//! The chat while nobody has it open: still answering, or answered and not yet seen, so a droplet
//! can say so until the chat is opened again.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Away {
    /// Open, or nothing has happened in it since it was last seen.
    #[default]
    Seen,
    /// Closed while a reply was on its way, which still is.
    Working,
    /// The reply on its way asks something, and waits for the answer.
    Asking,
    /// The reply came while it was closed.
    Done,
    /// The reply failed while it was closed.
    Failed,
}

/// How the chat's reply stands.
#[derive(Clone, Copy, Debug, Default)]
pub struct Reply {
    /// On its way.
    pub busy: bool,
    /// Waiting for you to answer something first.
    pub asking: bool,
    /// The last one failed.
    pub failed: bool,
}

impl Away {
    /// What it is next, with the chat open somewhere while `watched`.
    pub fn next(self, reply: Reply, watched: bool) -> Self {
        match (self, watched, reply.busy) {
            (_, true, _) => Self::Seen,
            (_, false, true) if reply.asking => Self::Asking,
            (_, false, true) => Self::Working,
            (Self::Working | Self::Asking, false, false) if reply.failed => Self::Failed,
            (Self::Working | Self::Asking, false, false) => Self::Done,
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
