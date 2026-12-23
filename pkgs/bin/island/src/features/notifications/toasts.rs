use std::time::{Duration, Instant};

use super::{
    card,
    exit::{Exit, Turns},
    notification::Notification,
    rows::ENTER_DRIFT,
};
use crate::{
    components::{measure::Measure, stack},
    panel::Countdown,
    spring::Spring,
    stage::{CONTENT_IN, CONTENT_OUT, SHAPE_SPRING},
    theme::app_color,
};

pub const MAX_VISIBLE: usize = 3;
/// How long a card shows when its app leaves it to the server.
const DURATION: Duration = Duration::from_millis(4500);
/// The least time a card gets once the pointer leaves, so one paused near its end does not vanish
/// the moment the pointer does.
const RESUME_AT_LEAST: Duration = Duration::from_millis(1000);

pub struct Card {
    pub id: u64,
    pub notification: Notification,
    pub lines: Option<usize>,
    pub y: Spring,
    pub exit: Exit,
    pub alpha: Spring,
    pub leaving: bool,
    pub visible: bool,
    /// When the card times out; set once it is visible while the pop-up shows, and cleared while
    /// the countdown is paused.
    pub due: Option<Instant>,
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
    pub fn height(&self) -> f32 {
        card::height(
            self.lines.unwrap_or(1),
            self.notification.buttons().next().is_some(),
        )
    }

    /// The room a leaving card still takes from those below it: all of it until it is mostly
    /// out of the way, then closing.
    fn folding(&self) -> f32 {
        if self.leaving {
            (self.height() + stack::GAP) * self.exit.room()
        } else {
            0.0
        }
    }

    /// How far it has risen as it leaves, back up the way it came in.
    pub fn lift(&self) -> f32 {
        self.exit.faded() * ENTER_DRIFT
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

pub struct Toasts {
    cards: Vec<Card>,
    next_id: u64,
    height: f32,
    /// The most the island may take while cards fold away: what it took when the first of them
    /// was dismissed, so one rising from below comes in at its bottom edge rather than growing it.
    ceiling: Option<f32>,
    overflow: usize,
    footer_count: usize,
    turns: Turns,
    pub footer: Spring,
    shown: bool,
    /// Over the island, which pauses the countdowns.
    pointer: bool,
}

impl Default for Toasts {
    fn default() -> Self {
        Self {
            cards: Vec::new(),
            next_id: 0,
            height: card::toasts_height(&[card::height(1, false)], false),
            ceiling: None,
            overflow: 0,
            footer_count: 0,
            turns: Turns::default(),
            footer: Spring::new(0.0, CONTENT_OUT, 0.002),
            shown: false,
            pointer: false,
        }
    }
}

impl Toasts {
    pub fn cards(&self) -> &[Card] {
        &self.cards
    }

    /// Grows by what folding cards still take, so the island closes with them.
    pub fn height(&self) -> f32 {
        let height = self.height + self.cards.iter().map(Card::folding).sum::<f32>();
        self.ceiling.map_or(height, |ceiling| height.min(ceiling))
    }

    /// Where each card is drawn, in the order of [`Self::cards`]: below every card folding away
    /// above it by what that one still takes, so they follow its edge up.
    pub fn drawn_y(&self) -> Vec<f32> {
        let mut above = 0.0;
        self.cards
            .iter()
            .map(|card| {
                let y = card.y.value() + above;
                above += card.folding();
                y
            })
            .collect()
    }

    pub fn is_empty(&self) -> bool {
        self.cards.iter().all(|card| card.leaving)
    }

    /// Whether there is anything to show them for: any card, or the last one until it has slid off.
    pub fn is_showing(&self) -> bool {
        !self.is_empty() || self.shown && self.cards.iter().any(|card| card.exit.is_sliding_off())
    }

    fn card_mut(&mut self, id: u64) -> Option<&mut Card> {
        self.cards.iter_mut().find(|card| card.id == id)
    }

    pub fn live_card_for(&self, notification: u32) -> Option<u64> {
        self.cards
            .iter()
            .find(|card| !card.leaving && card.notification.id == notification)
            .map(|card| card.id)
    }

    /// In place of its card if it has one, otherwise as a new card on top.
    pub fn show(&mut self, notification: Notification) {
        match self
            .live_card_for(notification.id)
            .and_then(|id| self.card_mut(id))
        {
            Some(card) => {
                card.notification = notification;
                card.lines = None;
                card.stop();
            }
            None => {
                let id = self.next_id;
                self.next_id += 1;
                self.cards.insert(
                    0,
                    Card {
                        id,
                        notification,
                        lines: None,
                        y: Spring::new(-ENTER_DRIFT, SHAPE_SPRING, 0.1),
                        exit: Exit::new(card::MIN_W),
                        alpha: Spring::new(0.0, CONTENT_IN, 0.002),
                        leaving: false,
                        visible: false,
                        due: None,
                        lifetime: None,
                        paused: None,
                        round: 0,
                        round_from: (1.0, Duration::ZERO),
                    },
                );
            }
        }
        // A new card may grow the island even while others fold away.
        self.ceiling = None;
        self.layout();
    }

    pub fn close(&mut self, notification: u32) -> Option<Notification> {
        self.dismiss(self.live_card_for(notification)?)
    }

    /// Rises and fades, as one whose time is up.
    pub fn dismiss(&mut self, id: u64) -> Option<Notification> {
        self.remove(id, |exit, _| exit.fade(CONTENT_OUT))
    }

    /// Slides off sideways, as one the user is done with.
    pub fn send_off(&mut self, id: u64) -> Option<Notification> {
        self.remove(id, |exit, turns| exit.slide(turns, Instant::now()))
    }

    fn remove(&mut self, id: u64, go: impl FnOnce(&mut Exit, &mut Turns)) -> Option<Notification> {
        let index = self
            .cards
            .iter()
            .position(|card| card.id == id && !card.leaving)?;
        self.ceiling = Some(self.height());
        let card = &mut self.cards[index];
        card.leaving = true;
        card.stop();
        let notification = card.notification.clone();
        if card.visible {
            go(&mut card.exit, &mut self.turns);
            // Those below take their new places at once, and are drawn lower by what it still
            // takes, so they rise with its edge.
            let room = card.height() + stack::GAP;
            for below in &mut self.cards[index + 1..] {
                below.y.shift(-room);
            }
        } else {
            card.exit.cut();
        }
        self.layout();
        Some(notification)
    }

    pub fn expired(&self, now: Instant) -> Vec<u64> {
        self.cards
            .iter()
            .filter(|card| card.due.is_some_and(|due| due <= now))
            .map(|card| card.id)
            .collect()
    }

    pub fn postpone(&mut self, id: u64, until: Instant) {
        if let Some(card) = self.card_mut(id) {
            let now = Instant::now();
            card.count_from(now, until.saturating_duration_since(now));
        }
    }

    pub fn due(&self) -> Option<Instant> {
        self.cards.iter().filter_map(|card| card.due).min()
    }

    /// Cards start timing out once the island shows them, those waiting below the stack too, so
    /// none waits forever behind ones that never time out; one that times out waits with what was
    /// missed.
    pub fn set_shown(&mut self, shown: bool) {
        self.shown = shown;
        self.arm();
    }

    /// Countdowns pause while the pointer is over, and carry on from where they were once it leaves.
    pub fn set_pointer(&mut self, over: bool, now: Instant) {
        self.pointer = over;
        for card in &mut self.cards {
            match (over, card.due, card.paused) {
                (true, Some(due), _) => {
                    card.paused = Some(due.saturating_duration_since(now));
                    card.due = None;
                    card.round += 1;
                }
                (false, _, Some(left)) => card.count_from(now, left.max(RESUME_AT_LEAST)),
                _ => {}
            }
        }
    }

    fn arm(&mut self) {
        if !self.shown {
            return;
        }
        let now = Instant::now();
        for card in &mut self.cards {
            if !card.leaving && card.lifetime.is_none() {
                let Some(timeout) = card.notification.timeout(DURATION) else {
                    continue;
                };
                card.lifetime = Some(timeout);
                if self.pointer {
                    card.paused = Some(timeout);
                } else {
                    card.count_from(now, timeout);
                }
            }
        }
    }

    /// True when any new card's body changed height.
    pub fn measure(&mut self, measure: &Measure<'_>) -> bool {
        let mut measured = false;
        for card in self.cards.iter_mut().filter(|card| card.lines.is_none()) {
            card.lines = Some(card::body_lines(
                &card.notification.body,
                card::MIN_W,
                card::BODY_LINES,
                measure,
            ));
            measured = true;
        }
        if measured {
            self.layout();
        }
        measured
    }

    fn layout(&mut self) {
        let mut y = 0.0;
        let mut heights = Vec::with_capacity(MAX_VISIBLE);
        let mut live = 0;

        // Cards past the most shown keep their places below the others, newest on top, so the next
        // one rises from the bottom as the stack moves up.
        for card in self.cards.iter_mut().filter(|card| !card.leaving) {
            live += 1;
            let height = card.height();
            card.y.retarget(y, SHAPE_SPRING);
            y += height + stack::GAP;
            if heights.len() == MAX_VISIBLE {
                card.visible = false;
                card.alpha.retarget(0.0, CONTENT_OUT);
                continue;
            }

            card.alpha.retarget(1.0, CONTENT_IN);
            card.visible = true;
            heights.push(height);
        }

        self.overflow = live - heights.len();
        self.height = if heights.is_empty() {
            // What the last one still takes includes a gap it no longer has below it.
            card::toasts_height(&[], false) - stack::GAP
        } else {
            card::toasts_height(&heights, self.overflow > 0)
        };
        if self.overflow > 0 {
            self.footer_count = self.overflow;
            self.footer.retarget(1.0, CONTENT_IN);
        } else {
            self.footer.retarget(0.0, CONTENT_OUT);
        }
        self.arm();
    }

    pub fn footer_count(&self) -> usize {
        self.footer_count
    }

    pub fn advance(&mut self, dt: f32, now: Instant) {
        for card in &mut self.cards {
            card.y.advance(dt, now);
            card.exit.advance(dt, now);
            card.alpha.advance(dt, now);
        }
        self.footer.advance(dt, now);
        self.cards
            .retain(|card| !(card.leaving && card.exit.is_done()));
        if !self.cards.iter().any(|card| card.leaving) {
            self.ceiling = None;
        }
    }

    pub fn is_settled(&self) -> bool {
        self.footer.is_settled()
            && self.cards.iter().all(|card| {
                card.y.is_settled() && card.exit.is_settled() && card.alpha.is_settled()
            })
    }
}

#[cfg(test)]
#[path = "toasts_test.rs"]
mod tests;
