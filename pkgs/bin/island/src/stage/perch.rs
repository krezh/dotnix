//! When each droplet kept over a fullscreen window shows whole: it comes in as its glyph, opens to
//! say what it is, and folds back to its glyph to rest, opening again whenever what it says
//! changes.

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use super::{CONTENT_OUT, SHAPE_SPRING};
use crate::spring::Spring;

/// How long it stays its glyph as it comes in, so it has grown before it opens.
pub const ARRIVE: Duration = Duration::from_millis(350);
/// How long it shows whole before it folds to rest.
pub const REST: Duration = Duration::from_secs(5);

struct Perch {
    /// What it said when it last opened.
    said: u64,
    opens_at: Instant,
    folds_at: Instant,
    reveal: Spring,
    folded: bool,
}

#[derive(Default)]
pub struct Perches {
    perches: HashMap<&'static str, Perch>,
}

impl Perches {
    /// Whether `name`, saying `said`, shows whole at `now`, and when that next changes.
    pub fn look(&mut self, name: &'static str, said: u64, now: Instant) -> (bool, Option<Instant>) {
        let perch = self.perches.entry(name).or_insert_with(|| Perch {
            said,
            opens_at: now + ARRIVE,
            folds_at: now + ARRIVE + REST,
            reveal: Spring::new(0.0, SHAPE_SPRING, 0.002),
            folded: true,
        });
        if perch.said != said {
            perch.said = said;
            // Still coming in, it opens when it would have; else it opens now.
            if now >= perch.opens_at {
                perch.opens_at = now;
            }
            perch.folds_at = perch.opens_at + REST;
        }
        let open = now >= perch.opens_at && now < perch.folds_at;
        let target = if open { 1.0 } else { 0.0 };
        if (perch.reveal.target() - target).abs() > 0.5 {
            perch
                .reveal
                .retarget(target, if open { SHAPE_SPRING } else { CONTENT_OUT });
            if open {
                perch.folded = false;
            }
        }
        let next = if now < perch.opens_at {
            Some(perch.opens_at)
        } else if now < perch.folds_at {
            Some(perch.folds_at)
        } else {
            None
        };
        (open, next)
    }

    pub fn advance(&mut self, dt: f32, now: Instant) -> Vec<&'static str> {
        let mut folded = Vec::new();
        for (&name, perch) in &mut self.perches {
            perch.reveal.advance(dt, now);
            if !perch.folded && perch.reveal.target() < 0.5 && perch.reveal.is_settled() {
                perch.folded = true;
                folded.push(name);
            }
        }
        folded
    }

    pub fn is_settled(&self) -> bool {
        self.perches.values().all(|perch| perch.reveal.is_settled())
    }

    pub fn reveal(&self, name: &str) -> f32 {
        self.perches
            .get(name)
            .map_or(1.0, |perch| perch.reveal.value().clamp(0.0, 1.0))
    }

    pub fn forget(&mut self, name: &str) {
        self.perches.remove(name);
    }

    pub fn clear(&mut self) {
        self.perches.clear();
    }
}

#[cfg(test)]
#[path = "perch_test.rs"]
mod tests;
