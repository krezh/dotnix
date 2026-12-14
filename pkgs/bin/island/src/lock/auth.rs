//! Who decides whether a password is right. The lock asks PAM; a login screen would ask its own
//! service, and nothing that shows the lock knows which it is.

use std::{
    sync::mpsc,
    task::{Context, Poll},
    time::Instant,
};

use futures::{
    StreamExt,
    channel::mpsc::{UnboundedReceiver, unbounded},
};

use super::{
    entry::{Asks, Entry},
    password::Password,
};
use crate::{key::Key, supervisor};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    Right,
    Wrong,
    /// It could not be told, and why in words.
    Failed(String),
}

pub trait Authenticator: Send + 'static {
    /// May take its time, as a wrong password usually does.
    fn check(&mut self, password: &Password) -> Verdict;
}

/// Takes anything but `wrong`, for trying the lock out.
pub struct Rehearsal;

impl Authenticator for Rehearsal {
    fn check(&mut self, password: &Password) -> Verdict {
        std::thread::sleep(std::time::Duration::from_millis(750));
        if password.bytes() == b"wrong" {
            Verdict::Wrong
        } else {
            Verdict::Right
        }
    }
}

/// Checks passwords on a thread of its own, one after the other.
pub struct Checker {
    passwords: mpsc::Sender<Password>,
    verdicts: UnboundedReceiver<Verdict>,
}

impl Checker {
    pub fn new(mut authenticator: impl Authenticator) -> Self {
        let (passwords, asked) = mpsc::channel::<Password>();
        let (answer, verdicts) = unbounded();
        supervisor::spawn("island-auth", move || {
            for password in asked {
                let verdict = authenticator.check(&password);
                drop(password);
                if answer.unbounded_send(verdict).is_err() {
                    return;
                }
            }
        });
        Self {
            passwords,
            verdicts,
        }
    }

    /// Does what `entry` asks for.
    fn ask(&self, entry: &mut Entry, asks: Asks, now: Instant) {
        if let Asks::Check(password) = asks
            && self.passwords.send(password).is_err()
        {
            let gone = Verdict::Failed("Cannot check passwords".to_owned());
            entry.answered(gone, now);
        }
    }

    /// Types `key` into `entry`; whether it was one that means anything.
    pub fn key(&self, entry: &mut Entry, key: &Key, now: Instant) -> bool {
        if key.name.is_empty() {
            return false;
        }
        let asks = entry.key(key, now);
        self.ask(entry, asks, now);
        true
    }

    /// Tells `entry` what became of the passwords sent off; whether anything did.
    pub fn answer(&mut self, entry: &mut Entry, cx: &mut Context<'_>, now: Instant) -> bool {
        let mut any = false;
        while let Poll::Ready(Some(verdict)) = self.verdicts.poll_next_unpin(cx) {
            let asks = entry.answered(verdict, now);
            self.ask(entry, asks, now);
            any = true;
        }
        any
    }
}
