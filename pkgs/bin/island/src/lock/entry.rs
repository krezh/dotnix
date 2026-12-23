//! Where unlocking stands: what has been typed, what came of it and whether the lock can still be
//! taken back. Draws nothing and asks no one itself.

use std::time::{Duration, Instant};

use tracing::debug;

use super::{auth::Verdict, keyboard::Keystroke, password::Password};

/// The password folds into the opening lock before the glass starts back.
const LEAVING: Duration = Duration::from_millis(240);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Locked,
    Checking,
    Refused,
    Leaving,
    /// On the way back to the bar.
    Open,
}

/// What a key asks for.
pub enum Asks {
    Nothing,
    Check(Password),
}

/// A password as far as it has been typed, and how many characters that is.
#[derive(Default)]
struct Typed {
    password: Option<Password>,
    count: usize,
}

impl Typed {
    fn clear(&mut self) {
        if let Some(password) = &mut self.password {
            password.clear();
        }
        self.count = 0;
    }

    /// Takes a key other than enter; whether that typed anything.
    fn key(&mut self, key: &Keystroke) -> Result<bool, String> {
        match key {
            Keystroke::Clear | Keystroke::Escape => {
                self.clear();
                Ok(false)
            }
            Keystroke::Backspace => {
                if let Some(password) = &mut self.password {
                    password.pop();
                }
                self.count = self.count.saturating_sub(1);
                Ok(false)
            }
            Keystroke::Typed(text) => {
                let password = match &mut self.password {
                    Some(password) => password,
                    None => self.password.insert(Password::new()?),
                };
                let typed = password.push(text.as_str());
                self.count += usize::from(typed);
                Ok(typed)
            }
            Keystroke::Enter | Keystroke::Other => Ok(false),
        }
    }
}

pub struct Entry {
    pub phase: Phase,
    typed: Typed,
    pub tries: u32,
    /// Why the last try could not be checked, if that is what happened.
    reason: Option<String>,
    pub caps: bool,
    grace_until: Option<Instant>,
    /// Typed while a password was being checked, for if that one is wrong.
    ahead: Typed,
    /// That was sent off too.
    ahead_sent: bool,
    left_at: Option<Instant>,
    /// Who logs in, said in place of asking for the password, on a login screen.
    pub name: Option<String>,
}

impl Entry {
    pub fn new(now: Instant, grace: Duration) -> Self {
        Self {
            phase: Phase::Locked,
            typed: Typed {
                password: Password::new().ok(),
                count: 0,
            },
            tries: 0,
            reason: None,
            caps: false,
            grace_until: (!grace.is_zero()).then(|| now + grace),
            ahead: Typed::default(),
            ahead_sent: false,
            left_at: None,
            name: None,
        }
    }

    /// Characters typed, each a dot.
    pub fn count(&self) -> usize {
        self.typed.count
    }

    pub fn on(&self) -> bool {
        self.phase != Phase::Open
    }

    /// How much longer the lock can be taken back.
    pub fn grace(&self, now: Instant) -> Option<Duration> {
        self.grace_until
            .filter(|_| self.phase == Phase::Locked)
            .and_then(|until| until.checked_duration_since(now))
            .filter(|left| !left.is_zero())
    }

    /// Ends the time in which the lock can be taken back without the password.
    pub fn end_grace(&mut self) {
        if self.grace_until.take().is_some() {
            debug!("the lock can no longer be taken back");
        }
    }

    pub fn leave(&mut self, now: Instant) {
        if matches!(self.phase, Phase::Leaving | Phase::Open) {
            return;
        }
        if let Some(password) = &mut self.typed.password {
            password.clear();
        }
        if let Some(password) = &mut self.ahead.password {
            password.clear();
        }
        self.grace_until = None;
        self.phase = Phase::Leaving;
        self.left_at = Some(now);
    }

    /// Moves on what time alone moves on; whether anything did.
    pub fn tick(&mut self, now: Instant) -> bool {
        if self.grace_until.is_some_and(|until| until <= now) {
            self.end_grace();
            return true;
        }
        if self.phase == Phase::Leaving && self.left_at.is_some_and(|at| at + LEAVING <= now) {
            self.phase = Phase::Open;
            return true;
        }
        false
    }

    pub fn next_tick(&self) -> Option<Instant> {
        match self.phase {
            Phase::Leaving => self.left_at.map(|at| at + LEAVING),
            _ => self.grace_until,
        }
    }

    fn check(&mut self) -> Asks {
        let Some(password) = self.typed.password.take() else {
            return Asks::Nothing;
        };
        debug!("checking the password");
        self.phase = Phase::Checking;
        Asks::Check(password)
    }

    pub fn key(&mut self, key: &Keystroke, now: Instant) -> Asks {
        if self.grace(now).is_some() {
            debug!("a key was pressed in time to take the lock back");
            self.leave(now);
            return Asks::Nothing;
        }
        let enter = matches!(key, Keystroke::Enter);
        match self.phase {
            Phase::Checking if self.ahead_sent => {}
            Phase::Checking if enter => self.ahead_sent = self.ahead.count > 0,
            Phase::Checking => {
                if let Err(error) = self.ahead.key(key) {
                    tracing::warn!("cannot store password: {error}");
                }
            }
            Phase::Locked | Phase::Refused if enter => {
                if self.typed.count > 0 {
                    return self.check();
                }
            }
            Phase::Locked | Phase::Refused => match self.typed.key(key) {
                Ok(true) => self.phase = Phase::Locked,
                Ok(false) => {}
                Err(error) => {
                    tracing::warn!("cannot store password: {error}");
                    self.complain("Cannot store password".to_owned());
                }
            },
            Phase::Leaving | Phase::Open => {}
        }
        Asks::Nothing
    }

    /// What became of the password sent off.
    pub fn answered(&mut self, verdict: Verdict, now: Instant) -> Asks {
        if self.phase != Phase::Checking {
            return Asks::Nothing;
        }
        if verdict == Verdict::Right {
            debug!("the password is right");
            self.leave(now);
            return Asks::Nothing;
        }
        self.reason = match verdict {
            Verdict::Failed(reason) => Some(reason),
            _ => None,
        };
        self.tries += 1;
        match &self.reason {
            Some(reason) => debug!(tries = self.tries, "cannot check the password: {reason}"),
            None => debug!(tries = self.tries, "the password is wrong"),
        }
        self.phase = Phase::Refused;
        self.typed = std::mem::take(&mut self.ahead);
        let sent = std::mem::take(&mut self.ahead_sent);
        if self.typed.count > 0 {
            self.phase = Phase::Locked;
            if sent {
                return self.check();
            }
        }
        Asks::Nothing
    }

    /// Something else that did not work, such as suspending.
    pub fn complain(&mut self, reason: String) {
        if matches!(self.phase, Phase::Locked | Phase::Refused) {
            self.typed.clear();
            self.reason = Some(reason);
            self.phase = Phase::Refused;
        }
    }

    /// What the field says in place of dots.
    pub fn says(&self, now: Instant) -> Option<String> {
        match self.phase {
            Phase::Refused => Some(self.reason.clone().unwrap_or_else(|| {
                let tries = if self.tries == 1 { "try" } else { "tries" };
                format!("Wrong password · {} {tries}", self.tries)
            })),
            Phase::Locked if self.grace(now).is_some() => Some("Move to go back".to_owned()),
            Phase::Locked if self.typed.count == 0 && self.caps => {
                Some("Caps Lock is on".to_owned())
            }
            Phase::Locked if self.typed.count == 0 => Some(
                self.name
                    .clone()
                    .unwrap_or_else(|| "Enter password".to_owned()),
            ),
            _ => None,
        }
    }
}

#[cfg(test)]
#[path = "entry_test.rs"]
mod tests;
