//! The notifications one island shows as pop-ups, newest first, and how long each stays.

use std::{
    cmp::Reverse,
    time::{Duration, Instant},
};

use super::{card, notification::Notification};
use crate::{
    components::measure::Measure,
    panel::Countdown,
    stage::{MOST, PIECE_TURN as TURN},
    theme::app_color,
};

/// How much longer one whose app leaves its time to the server shows for each line past the first.
const LINE: Duration = Duration::from_secs(1);
/// What a card takes to come out, on top of its time, so it can be read for all of that.
const ARRIVAL: Duration = Duration::from_millis(400);
/// The least time a card gets once the pointer leaves, so one paused near its end does not vanish
/// the moment the pointer does.
const RESUME_AT_LEAST: Duration = Duration::from_millis(1000);
/// Those that came together go together: one with no more than this left goes with one that is due.
const TOGETHER: Duration = Duration::from_millis(150);
/// Those that come this soon after the first come with it.
const OPENING: Duration = Duration::from_millis(100);

pub struct Card {
    pub id: u64,
    pub notification: Notification,
    /// How long it shows when its app leaves that to the server.
    fallback: Duration,
    lines: Option<usize>,
    /// When the card times out; set once it shows, and cleared while the countdown is paused.
    due: Option<Instant>,
    lifetime: Option<Duration>,
    paused: Option<Duration>,
    /// Counts each pause and resume, so its countdown bar animates afresh from where it is.
    round: u32,
    /// The part of its time left, and the time that is, when this round of counting down started.
    /// Fixed for the round: the bar's animation times itself from its first frame, so it must be
    /// given the same start and length on every redraw.
    round_from: (f32, Duration),
}

impl Card {
    #[cfg(test)]
    pub fn height(&self) -> f32 {
        card::height(
            self.lines.unwrap_or(1),
            self.notification.buttons().next().is_some(),
        )
    }

    /// `None` while it is not counting down, such as a critical one, which stays until dismissed.
    pub fn countdown(&self) -> Option<Countdown> {
        let lifetime = self.lifetime?;
        let (left, running) = match (self.paused, self.due) {
            (Some(left), _) => (fraction(left, lifetime), None),
            (None, Some(_)) => (self.round_from.0, Some(self.round_from.1)),
            (None, None) => return None,
        };
        Some(Countdown {
            left,
            running,
            round: self.round,
            color: app_color(&self.notification.app),
        })
    }

    fn count_from(&mut self, now: Instant, left: Duration) {
        let lifetime = self.lifetime.unwrap_or(left);
        self.due = Some(now + left);
        self.paused = None;
        self.round_from = (fraction(left, lifetime), left);
        self.round += 1;
    }

    /// How long it shows in all, or `None` for one that stays until dismissed.
    fn time(&self) -> Option<Duration> {
        let more = self.lines.unwrap_or(1).saturating_sub(1) as u32;
        Some(self.notification.timeout(self.fallback + LINE * more)? + ARRIVAL)
    }

    /// Its time follows how much it says, once that is known.
    fn stretch(&mut self, now: Instant) {
        let (Some(time), Some(before)) = (self.time(), self.lifetime) else {
            return;
        };
        let more = time.saturating_sub(before);
        if more.is_zero() {
            return;
        }
        self.lifetime = Some(time);
        if let Some(due) = self.due {
            self.count_from(now, due.saturating_duration_since(now) + more);
        } else if let Some(left) = &mut self.paused {
            *left += more;
        }
    }

    fn stop(&mut self) {
        self.due = None;
        self.paused = None;
        self.lifetime = None;
    }
}

fn fraction(left: Duration, lifetime: Duration) -> f32 {
    if lifetime.is_zero() {
        return 0.0;
    }
    (left.as_secs_f32() / lifetime.as_secs_f32()).clamp(0.0, 1.0)
}

#[derive(Default)]
pub struct Toasts {
    cards: Vec<Card>,
    /// Those whose turn to come in is still ahead, oldest first.
    coming: Vec<Card>,
    next_id: u64,
    shown: bool,
    /// When the first of those showing came.
    opened: Option<Instant>,
    /// When the next one may come or go, after one that just did.
    turn: Option<Instant>,
    /// The last one that came was critical.
    urgent: bool,
    /// Over the island, which pauses the countdowns.
    pointer: bool,
}

impl Toasts {
    pub fn cards(&self) -> &[Card] {
        &self.cards
    }

    pub fn is_empty(&self) -> bool {
        self.cards.is_empty()
    }

    /// Every one it has, those still to come in too.
    pub fn all(&self) -> impl Iterator<Item = &Card> {
        self.cards.iter().chain(&self.coming)
    }

    fn card_mut(&mut self, id: u64) -> Option<&mut Card> {
        let coming = self.coming.iter_mut();
        self.cards
            .iter_mut()
            .chain(coming)
            .find(|card| card.id == id)
    }

    /// Lets in those whose turn it is: all while the pop-ups open, otherwise one at a time, each
    /// moving those older than it down by one. A critical one goes first and waits only for another
    /// such. Of more than fit, only the newest pass through; the others wait in the count right away.
    pub fn admit(&mut self, now: Instant) {
        while !self.coming.is_empty() {
            let urgent = self
                .coming
                .iter()
                .position(|card| card.notification.critical);
            let opening = self.opened.is_some_and(|at| now < at + OPENING);
            let together = !self.shown || self.cards.is_empty() || opening;
            if !together {
                let ahead = urgent.is_some() && !self.urgent;
                if !ahead && self.turn.is_some_and(|turn| turn > now) {
                    break;
                }
                if urgent.is_none() && self.cards.len() >= MOST {
                    let past = self.coming.len().saturating_sub(MOST);
                    self.cards.extend(self.coming.drain(..past));
                }
            }
            if self.cards.is_empty() {
                self.opened = Some(now);
            }
            let next = self.coming.remove(urgent.unwrap_or(0));
            let older = self.cards.iter().position(|card| card.id < next.id);
            let place = older.unwrap_or(self.cards.len());
            if !together && place < MOST {
                self.turn = Some(now + TURN);
                self.urgent = urgent.is_some();
            }
            self.cards.insert(place, next);
            if let Some(waiting) = self.cards.get_mut(MOST..) {
                waiting.sort_by_key(|card| Reverse(card.id));
            }
        }
        self.keep_time(now);
    }

    pub fn live_card_for(&self, notification: u32) -> Option<u64> {
        self.all()
            .find(|card| card.notification.id == notification)
            .map(|card| card.id)
    }

    /// In place of its card if it has one, otherwise as a new card on top; for `fallback` when its
    /// app leaves that to the server.
    pub fn show(&mut self, notification: Notification, fallback: Duration, now: Instant) {
        match self
            .live_card_for(notification.id)
            .and_then(|id| self.card_mut(id))
        {
            Some(card) => {
                card.notification = notification;
                card.fallback = fallback;
                card.lines = None;
                card.stop();
            }
            None => {
                let id = self.next_id;
                self.next_id += 1;
                self.coming.push(Card {
                    id,
                    notification,
                    fallback,
                    lines: None,
                    due: None,
                    lifetime: None,
                    paused: None,
                    round: 0,
                    round_from: (1.0, Duration::ZERO),
                });
            }
        }
        self.admit(now);
    }

    pub fn close(&mut self, notification: u32, now: Instant) -> Option<Notification> {
        self.dismiss(self.live_card_for(notification)?, now)
    }

    pub fn dismiss(&mut self, id: u64, now: Instant) -> Option<Notification> {
        let gone = match self.cards.iter().position(|card| card.id == id) {
            Some(index) => self.cards.remove(index),
            None => {
                let index = self.coming.iter().position(|card| card.id == id)?;
                self.coming.remove(index)
            }
        };
        self.admit(now);
        Some(gone.notification)
    }

    /// Those whose turn it is to go: all at once when none is left after them, otherwise the topmost,
    /// the next a moment later, so those below move up and one waiting comes out for each.
    pub fn expired(&mut self, now: Instant) -> Vec<u64> {
        if self.next_out().is_none_or(|due| due > now) {
            return Vec::new();
        }
        let is_due = |card: &&Card| card.due.is_some_and(|due| due <= now + TOGETHER);
        let mut gone: Vec<u64> = self
            .cards
            .iter()
            .filter(is_due)
            .map(|card| card.id)
            .collect();
        if gone.len() < self.all().count() {
            gone.truncate(1);
            self.turn = Some(now + TURN);
        }
        gone
    }

    pub fn postpone(&mut self, id: u64, until: Instant, now: Instant) {
        if let Some(card) = self.card_mut(id) {
            card.count_from(now, until.saturating_duration_since(now));
        }
    }

    /// When one next comes in or times out.
    pub fn due(&self) -> Option<Instant> {
        let next_in = self.turn.filter(|_| !self.coming.is_empty());
        next_in.into_iter().chain(self.next_out()).min()
    }

    fn next_out(&self) -> Option<Instant> {
        let due = self.cards.iter().filter_map(|card| card.due).min()?;
        Some(self.turn.map_or(due, |turn| turn.max(due)))
    }

    /// Cards start timing out once the island shows them; one that times out waits with what was
    /// missed.
    pub fn set_shown(&mut self, shown: bool, now: Instant) {
        if shown && !self.shown {
            self.opened = Some(now);
        }
        self.shown = shown;
        self.admit(now);
    }

    /// Countdowns pause while the pointer is over, and carry on from where they were once it leaves.
    pub fn set_pointer(&mut self, over: bool, now: Instant) {
        self.pointer = over;
        self.keep_time(now);
    }

    /// Those out count down; those waiting in the count hold until they come out, unless every one
    /// out stays until dismissed, so none waits forever.
    fn keep_time(&mut self, now: Instant) {
        let stuck = self
            .cards
            .iter()
            .take(MOST)
            .all(|card| card.time().is_none());
        for (at, card) in self.cards.iter_mut().enumerate() {
            let Some(time) = card.time() else {
                continue;
            };
            let counts = !self.pointer && (at < MOST || stuck);
            let begun = card.round > 0;
            match (card.due, card.paused) {
                (Some(due), _) if !counts => {
                    card.paused = Some(due.saturating_duration_since(now));
                    card.due = None;
                    card.round += 1;
                }
                (None, Some(left)) if counts && begun => {
                    card.count_from(now, left.max(RESUME_AT_LEAST));
                }
                (None, Some(left)) if counts && self.shown => card.count_from(now, left),
                (None, None) if self.shown => {
                    card.lifetime = Some(time);
                    if counts {
                        card.count_from(now, time);
                    } else {
                        card.paused = Some(time);
                    }
                }
                _ => {}
            }
        }
    }

    /// True when any new card's body changed height.
    pub fn measure(&mut self, measure: &Measure<'_>, now: Instant) -> bool {
        let mut measured = false;
        for card in self.cards.iter_mut().filter(|card| card.lines.is_none()) {
            card.lines = Some(card::body_lines(
                &card.notification.body,
                card::MIN_W,
                card::BODY_LINES,
                measure,
            ));
            card.stretch(now);
            measured = true;
        }
        measured
    }
}

#[cfg(test)]
#[path = "toasts_test.rs"]
mod tests;
