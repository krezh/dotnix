//! Says which sea is playing and since when, so the lock can go on from it. The screensaver holds
//! a lock on the file that says it for as long as it runs, which also keeps a second one out.

use std::{
    collections::hash_map::RandomState,
    fs::File,
    hash::BuildHasher,
    io::{Read, Write},
    time::{Duration, Instant},
};

use crate::{only, time::monotonic_at};

const WHAT: &str = "screensaver";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Playing {
    pub seed: u64,
    /// When it started, by [`monotonic_at`].
    pub since: Duration,
}

impl Playing {
    /// One nobody has seen yet.
    pub fn new() -> Self {
        Self {
            seed: RandomState::new().hash_one(0),
            since: monotonic_at(Instant::now()),
        }
    }

    pub fn elapsed(&self) -> Duration {
        self.elapsed_at(Instant::now())
    }

    /// How long it will have played at `now`, such as when a frame is shown.
    pub fn elapsed_at(&self, now: Instant) -> Duration {
        monotonic_at(now).saturating_sub(self.since)
    }

    fn written(&self) -> String {
        format!("{} {}", self.seed, self.since.as_nanos())
    }

    fn read(text: &str) -> Option<Self> {
        let (seed, since) = text.split_once(' ')?;
        Some(Self {
            seed: seed.parse().ok()?,
            since: Duration::from_nanos(since.parse().ok()?),
        })
    }
}

/// Says `playing` for as long as what it returns is kept; `None` if another already plays.
pub fn hold(playing: Playing) -> Result<Option<File>, String> {
    let Some(mut file) = only::hold(WHAT)? else {
        return Ok(None);
    };
    file.set_len(0)
        .and_then(|()| file.write_all(playing.written().as_bytes()))
        .map_err(|error| format!("cannot say what plays: {error}"))?;
    Ok(Some(file))
}

/// What the screensaver is playing, if it is.
pub fn now() -> Option<Playing> {
    let mut text = String::new();
    only::held(WHAT)?.read_to_string(&mut text).ok()?;
    Playing::read(&text)
}

#[cfg(test)]
#[path = "playing_test.rs"]
mod tests;
