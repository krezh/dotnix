//! How the lock's parts come and go: the time leads, the date hangs from it, the field from the
//! date, and the rest follows the field. Out of the bar, where all of it starts at one height, they
//! fall together instead, or they would pass through each other. Once there, nothing moves.

use std::time::{Duration, Instant};

use super::item::{Item, POUR};
use crate::spring::{Spring, SpringConfig};

/// The glass's sides draw in ahead of its foot.
pub const SIDE: SpringConfig = SpringConfig::new(120.0, 21.9, 1.0);
pub const FOOT: SpringConfig = SpringConfig::new(70.0, 15.1, 1.0);

/// How everything falls out of the bar, and the time always.
pub const FALL: SpringConfig = SpringConfig::new(78.0, 15.9, 1.0);

/// How far what hangs is from what it hangs from, coming and going.
pub const GAP: (SpringConfig, SpringConfig) = (
    SpringConfig::new(60.0, 15.5, 1.0),
    SpringConfig::new(200.0, 28.3, 1.0),
);
pub const DROP: (SpringConfig, SpringConfig) = (SpringConfig::new(50.0, 14.1, 1.0), POUR);

/// How the field follows the date down and back, and how it goes.
pub const FIELD: (SpringConfig, SpringConfig) = (
    SpringConfig::new(106.0, 16.7, 1.0),
    SpringConfig::new(90.0, 19.0, 1.0),
);
pub const FIELD_GOES: SpringConfig = SpringConfig::new(300.0, 34.6, 1.0);

/// How what the screensaver did not show comes in as that gives way, and when.
pub const APPEARS: SpringConfig = SpringConfig::new(60.0, 15.5, 1.0);
pub const FIELD_AFTER: Duration = Duration::from_millis(300);
const REST_AFTER: Duration = Duration::from_millis(450);
const EACH_AFTER: Duration = Duration::from_millis(90);

/// Following goes by steps no longer than this, so it looks the same at any frame rate.
pub const STEP: f32 = 0.004;

/// Across, down and in size.
pub struct Ways {
    pub x: SpringConfig,
    pub y: SpringConfig,
    pub by: SpringConfig,
}

/// How `item` flies, to the lock if `on`; out of the bar if it does not `hang`.
pub fn ways(item: Item, on: bool, hangs: bool) -> Ways {
    let config = |stiffness, damping| SpringConfig::new(stiffness, damping, 1.0);
    let (x, y, by) = match (item, on) {
        (Item::Clock, true) => (config(120.0, 17.7), FALL, config(62.0, 15.7)),
        (Item::Date, true) => (config(133.0, 18.7), config(133.0, 18.7), config(55.0, 14.8)),
        (_, true) => (POUR, tail(order(item)), POUR),
        (Item::Clock, false) => (POUR, POUR, config(130.0, 22.8)),
        // Any slower and the foot of the glass would catch up with it.
        (Item::Date, false) => (POUR, config(300.0, 34.6), config(130.0, 22.8)),
        (_, false) => (POUR, POUR, POUR),
    };
    let y = if on && !hangs { FALL } else { y };
    Ways { x, y, by }
}

/// How high something is that heads for its place, or for where what it hangs from has it until
/// that is there.
pub struct Hung {
    y: Spring,
    to: f32,
}

impl Hung {
    pub fn new(at: f32) -> Self {
        Self {
            y: Spring::new(at, POUR, 0.02),
            to: at,
        }
    }

    /// Sends it to `to`, unless it is already on its way there.
    pub fn aim(&mut self, to: f32, config: SpringConfig) {
        if self.to != to {
            self.to = to;
            self.y.retarget(to, config);
        }
    }

    /// Is at `at` at once, wherever it is to go.
    pub fn put(&mut self, at: f32) {
        self.y.reset(at);
    }

    /// Goes up or down after `pulled`, or where it is to go without.
    pub fn fall(&mut self, pulled: Option<f32>, dt: f32, now: Instant) {
        self.y.follow(pulled.unwrap_or(self.to));
        self.y.advance(dt, now);
    }

    pub fn at(&self) -> f32 {
        self.y.value()
    }

    /// Where it is to be.
    pub fn to(&self) -> f32 {
        self.to
    }

    pub fn is_settled(&self) -> bool {
        self.y.is_settled()
    }

    /// Hangs where it is to be.
    pub fn is_there(&self) -> bool {
        self.is_settled() && self.at() == self.to
    }
}

/// Which of its row an item is, each a little behind the one before.
pub fn order(item: Item) -> u32 {
    match item {
        Item::Bluetooth | Item::Restart => 1,
        Item::Audio | Item::Power => 2,
        _ => 0,
    }
}

/// How the one `order` along its row follows the field.
pub fn tail(order: u32) -> SpringConfig {
    match order {
        0 => SpringConfig::new(80.0, 14.5, 1.0),
        1 => SpringConfig::new(67.0, 13.3, 1.0),
        _ => SpringConfig::new(55.0, 12.0, 1.0),
    }
}

pub fn appears_after(order: u32) -> Duration {
    REST_AFTER + EACH_AFTER * order
}
