//! Each island's tray: its icons coming and going, which of them fold away behind the fold, and a
//! new app's drop rising into it.

use std::{collections::HashMap, time::Instant};

use super::{arrival::Arrival, sni::TrayItem};
use crate::{features::Local, presence::Presence, spring::Spring, spring::SpringConfig};

pub(super) const ICON: f32 = 18.0;
const MOTION: SpringConfig = SpringConfig::new(420.0, 41.0, 1.0);
/// The fold's knock as a drop goes into it: a quick swell that rings out once.
const BUMP: SpringConfig = SpringConfig::new(420.0, 22.0, 1.0);
/// How hard a drop knocks the fold, for each point a second it rises at, and at most.
const KNOCK: f32 = 0.06;
const KNOCK_MAX: f32 = 14.0;
/// The fewest apps that fold away; with fewer, they all stay in the bar.
const FOLDS_FROM: usize = 2;

pub struct Icons {
    pub(super) slots: Presence<TrayItem>,
    /// Each app's place in the bar, by key: 1 there, 0 folded away.
    shown: HashMap<String, Spring>,
    /// When each app went behind the fold, as a count that only goes up, so the newest show.
    folded_at: HashMap<String, u64>,
    folds: u64,
    fold: Spring,
    bump: Spring,
    pub(super) arrival: Option<Arrival>,
}

impl Default for Icons {
    fn default() -> Self {
        Self {
            slots: Presence::new(MOTION),
            shown: HashMap::new(),
            folded_at: HashMap::new(),
            folds: 0,
            fold: Spring::new(0.0, MOTION, 0.002),
            bump: Spring::new(0.0, BUMP, 0.002),
            arrival: None,
        }
    }
}

/// Folds away rather than staying in the bar: neither pinned nor asking for attention.
pub(super) fn folds_away(item: &TrayItem) -> bool {
    !item.pinned && !item.attention
}

impl Icons {
    /// How much of its place in the bar the app `key` takes, from 0 to 1.
    pub fn shown(&self, key: &str) -> f32 {
        self.shown
            .get(key)
            .map_or(1.0, |spring| spring.value().clamp(0.0, 1.0))
    }

    /// Whether the app `key` stays in the bar.
    pub fn in_bar(&self, key: &str) -> bool {
        self.shown
            .get(key)
            .is_none_or(|spring| spring.target() > 0.5)
    }

    /// How much of its place the fold takes, from 0 to 1.
    pub fn fold(&self) -> f32 {
        self.fold.value().clamp(0.0, 1.0)
    }

    /// The fold's knock as a drop goes into it.
    pub fn bump(&self) -> f32 {
        self.bump.value().max(0.0)
    }

    /// The apps behind the fold, in the order they went there, newest last: not those on their
    /// way out, nor one whose drop has yet to go into the bar.
    pub fn folded(&self) -> Vec<&TrayItem> {
        let rising = self
            .arrival
            .as_ref()
            .filter(|arrival| !arrival.landed())
            .map(|arrival| arrival.key.as_str());
        let mut folded: Vec<(u64, &TrayItem)> = self
            .slots
            .iter()
            .filter(|slot| {
                slot.presence.target() > 0.5
                    && !self.in_bar(&slot.key)
                    && Some(slot.key.as_str()) != rising
            })
            .map(|slot| {
                let at = self.folded_at.get(&slot.key).copied().unwrap_or_default();
                (at, &slot.item)
            })
            .collect();
        folded.sort_by_key(|(at, _)| *at);
        folded.into_iter().map(|(_, item)| item).collect()
    }
}

impl Local for Icons {
    fn advance(&mut self, dt: f32, now: Instant) {
        self.slots.advance(dt, now);
        for spring in self.shown.values_mut() {
            spring.advance(dt, now);
        }
        self.fold.advance(dt, now);
        self.bump.advance(dt, now);
        if let Some(arrival) = &mut self.arrival {
            if let Some(speed) = arrival.advance(dt, now) {
                self.bump.kick((speed * KNOCK).min(KNOCK_MAX));
            }
            if arrival.is_done() {
                self.arrival = None;
            }
        }
    }

    /// Icons that need attention breathe, so they keep frames coming.
    fn is_settled(&self) -> bool {
        self.is_still() && !self.slots.iter().any(|slot| slot.item.attention)
    }

    /// Breathing alone is slow enough for the ambient pace.
    fn is_drifting(&self) -> bool {
        self.is_still()
    }
}

impl Icons {
    fn is_still(&self) -> bool {
        self.slots.is_settled()
            && self.shown.values().all(Spring::is_settled)
            && self.fold.is_settled()
            && self.bump.is_settled()
            && self.arrival.is_none()
    }
}

pub(super) fn sync(items: &[TrayItem], icons: &mut Icons, animate: bool) {
    let folds = items.iter().filter(|item| folds_away(item)).count() >= FOLDS_FROM;
    let fold_out = icons.fold.value() > 0.5;
    let new: Vec<String> = items
        .iter()
        .filter(|item| icons.slots.iter().all(|slot| slot.key != item.key))
        .map(|item| item.key.clone())
        .collect();
    let keyed: Vec<(String, TrayItem)> = items
        .iter()
        .map(|item| (item.key.clone(), item.clone()))
        .collect();
    icons.slots.sync(&keyed, animate);
    for item in items {
        let target = if folds && folds_away(item) { 0.0 } else { 1.0 };
        let spring = icons
            .shown
            .entry(item.key.clone())
            .or_insert_with(|| Spring::new(1.0 - target, MOTION, 0.002));
        let folding = target == 0.0 && spring.target() != 0.0;
        if folding || (target == 0.0 && !icons.folded_at.contains_key(&item.key)) {
            icons.folds += 1;
            icons.folded_at.insert(item.key.clone(), icons.folds);
        }
        if animate && !new.contains(&item.key) {
            spring.retarget(target, MOTION);
        } else {
            spring.reset(target);
        }
        let arrives = animate && folds && fold_out && folds_away(item) && new.contains(&item.key);
        if arrives {
            icons.arrival = Some(Arrival::new(item.key.clone()));
        }
    }
    icons
        .shown
        .retain(|key, _| icons.slots.iter().any(|slot| slot.key == *key));
    let shown = &icons.shown;
    icons
        .folded_at
        .retain(|key, _| shown.get(key).is_some_and(|spring| spring.target() == 0.0));
    if icons
        .arrival
        .as_ref()
        .is_some_and(|arrival| !items.iter().any(|item| item.key == arrival.key))
    {
        icons.arrival = None;
    }
    let fold = if folds { 1.0 } else { 0.0 };
    if animate {
        icons.fold.retarget(fold, MOTION);
    } else {
        icons.fold.reset(fold);
    }
}
