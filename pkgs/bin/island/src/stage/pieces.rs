//! A column of separate pieces of the island's glass, and how they move: each splits off the one
//! above it, melts back into it, and those there is no room for pour into a count below. Over a
//! fullscreen window, where the bar is away, each comes up as a drop of its own and sinks again.

use std::time::{Duration, Instant};

use super::{COLLAPSED_H, CONTENT_OUT, SHAPE_SPRING, Shape};
use crate::{
    merge::{Join, Piece as Glass},
    panel::SharedString,
    spring::{Spring, SpringConfig},
};

/// Between one piece and the next.
pub const GAP: f32 = 8.0;
/// The corners of a piece grown to its size.
pub const RADIUS: f32 = 16.0;
/// The most of those that wait their turn out at once.
pub const MOST: usize = 3;
/// The count of those waiting.
pub const COUNT_W: f32 = 92.0;
pub const COUNT_H: f32 = 26.0;
/// A piece poured into the count, and how far over it that hangs before it does.
const DROPLET_W: f32 = 48.0;
const DROPLET_OVER: f32 = 12.0;
/// How far one droplet pulls clear before the thread lets go, and how near it comes back before
/// the thread catches it again.
const SNAP: f32 = 7.0;
const CATCH: f32 = 4.0;
/// How far a piece pulls clear of the one it splits off before the film between them lets go.
const FILM_SNAP: f32 = 5.0;
/// Half a thread's thickness as it is caught, as a share of half the count's height.
const THREAD: f32 = 0.45;
/// How softly a film, a drop near the one above it, a droplet and a thread blend.
const FILM_BLEND: f32 = 10.0;
const DROP_BLEND: f32 = 8.0;
const DROPLET_BLEND: f32 = 7.0;
const THREAD_BLEND: f32 = 6.0;
/// How much bigger than a drop a piece is once its corners are its own.
const ROUNDED_AT: f32 = 30.0;
/// One poured with less than this over the droplet's height goes in from where it is.
const LITTLE: f32 = 12.0;
/// How fast the count swells as one pours into it.
const KNOCK: f32 = 2.4;

/// Out, ringing once, and back in.
const SPLIT: SpringConfig = SpringConfig::new(157.9, 20.1, 1.0);
const MERGE: SpringConfig = SpringConfig::new(195.0, 27.9, 1.0);
/// How fast a thread takes hold and lets go.
const NECK: SpringConfig = SpringConfig::new(2014.2, 89.8, 1.0);
/// What a piece holds coming in.
pub const WORDS: SpringConfig = SpringConfig::new(322.3, 35.9, 1.0);
/// The room one that sank left closing.
const FOLD: SpringConfig = SpringConfig::new(260.0, 32.2, 1.0);

/// How long after the last piece starts going the bar's own things come back.
pub const BAR_BACK: Duration = Duration::from_millis(140);
/// Between one that comes or goes and the next, so the column flows on rather than closing to open
/// again.
pub const TURN: Duration = Duration::from_millis(400);
/// How long one takes to come out from behind the one above it.
const CLEAR: f32 = 0.15;
/// Between several that come at once.
const APART: f32 = 0.06;

/// One the island is asked to show.
#[derive(Clone, Debug, PartialEq)]
pub struct Wanted {
    pub key: SharedString,
    pub size: Shape,
    /// Waits in the count when there are more than [`MOST`]; any other always shows.
    pub queues: bool,
}

/// Where what a piece holds is this frame: from the middle of the column across and its top down.
#[derive(Clone, Debug, PartialEq)]
pub struct View {
    pub key: SharedString,
    pub at: (f32, f32),
    pub size: Shape,
    /// Left, top, right and bottom of what shows of it.
    pub clip: [f32; 4],
    pub opacity: f32,
    /// On its way out, so the pointer goes through it.
    pub gone: bool,
}

/// The count's words, likewise.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Count {
    pub count: usize,
    pub at: (f32, f32),
    /// Left, top, right and bottom of its glass.
    pub clip: [f32; 4],
    pub opacity: f32,
}

/// A hold between two pieces: caught as they come close, let go as they part.
struct Neck {
    spring: Spring,
    held: bool,
}

impl Neck {
    fn new(held: bool) -> Self {
        Self {
            spring: Spring::new(if held { 1.0 } else { 0.0 }, NECK, 0.002),
            held,
        }
    }

    /// How firm it is with `gap` between the two, `nearing` or parting.
    fn hold(&mut self, gap: f32, nearing: bool, snap: f32) -> f32 {
        if self.held && !nearing && gap > snap {
            self.held = false;
        } else if !self.held && nearing && gap < CATCH {
            self.held = true;
        }
        self.spring.follow(if self.held { 1.0 } else { 0.0 });
        self.spring.value().clamp(0.0, 1.0)
    }
}

/// How one there is no room for goes into the count, or comes back out of it.
struct Pour {
    /// 0 over the count, 1 inside it.
    at: Spring,
    neck: Neck,
    /// It is in the count's number.
    counted: bool,
}

struct Part {
    key: SharedString,
    size: Shape,
    /// The bar itself, grown into it; any other is a piece of its own.
    core: bool,
    gone: bool,
    /// What it holds has started to show; until then its glass is anyone's.
    seen: bool,
    words: Spring,
    /// Its glass, which what it holds is uncovered by.
    w: Spring,
    h: Spring,
    /// How far it has split off the one above it.
    out: Spring,
    /// How far out it was as it started to go.
    left: f32,
    film: Neck,
    /// Comes out from behind the one above it rather than from in front.
    under: bool,
    /// How far up it has come as a drop, how much room it has taken, and how big the drop is.
    bead: Spring,
    room: Spring,
    low: f32,
    /// How tall it stands in the column: its size, or as far as it had grown when it was poured.
    full: f32,
    pour: Option<Pour>,
}

fn share(value: f32) -> f32 {
    value.clamp(0.0, 1.0)
}

fn mix(from: f32, to: f32, at: f32) -> f32 {
    from + (to - from) * at
}

fn go(spring: &mut Spring, to: f32, how: SpringConfig, now: Instant, wait: f32) {
    if wait > 0.0 {
        spring.retarget_at(to, how, now + Duration::from_secs_f32(wait));
    } else {
        spring.retarget(to, how);
    }
}

impl Part {
    fn new(wanted: &Wanted) -> Self {
        let part = |value| Spring::new(value, SPLIT, 0.0005);
        let length = |value| Spring::new(value, SHAPE_SPRING, 0.05);
        Self {
            key: wanted.key.clone(),
            size: wanted.size,
            core: false,
            gone: false,
            seen: false,
            words: Spring::new(0.0, WORDS, 0.002),
            w: length(wanted.size.w),
            h: length(wanted.size.h),
            out: part(0.0),
            left: 1.0,
            film: Neck::new(false),
            under: false,
            bead: part(1.0),
            room: part(1.0),
            low: COLLAPSED_H,
            full: wanted.size.h,
            pour: None,
        }
    }

    fn springs(&mut self) -> impl Iterator<Item = &mut Spring> {
        [
            &mut self.words,
            &mut self.w,
            &mut self.h,
            &mut self.out,
            &mut self.film.spring,
            &mut self.bead,
            &mut self.room,
        ]
        .into_iter()
        .chain(
            self.pour
                .iter_mut()
                .flat_map(|pour| [&mut pour.at, &mut pour.neck.spring]),
        )
    }

    fn is_settled(&self) -> bool {
        !self.gone
            && self.pour.is_none()
            && [
                &self.words,
                &self.w,
                &self.h,
                &self.out,
                &self.film.spring,
                &self.bead,
                &self.room,
            ]
            .into_iter()
            .all(Spring::is_settled)
    }

    /// Off the bar, now `bar` big, its own glass behind the one above it.
    fn split(&mut self, bar: Shape, now: Instant, wait: f32) {
        if self.core {
            self.core = false;
            self.out.reset(0.0);
            self.w.reset(bar.w);
            self.h.reset(bar.h);
            self.w.retarget(self.size.w, SHAPE_SPRING);
            self.h.retarget(self.size.h, SHAPE_SPRING);
        }
        self.film.held = true;
        go(&mut self.out, 1.0, SPLIT, now, wait);
    }

    /// No bigger than the one `above` it, so nothing of it shows past that from behind.
    fn hide_behind(&mut self, above: Shape) {
        self.w.retarget(self.size.w.min(above.w), SHAPE_SPRING);
        self.h.retarget(self.size.h.min(above.h), SHAPE_SPRING);
    }

    /// Its glass as it is now, the bar `bar` big.
    fn now(&self, bar: Shape) -> Shape {
        if self.core {
            bar
        } else {
            Shape {
                w: self.w.value(),
                h: self.h.value(),
            }
        }
    }

    /// Away where it is: down as a drop when `alone`, otherwise back into the one `above` it.
    fn leave(&mut self, above: Option<Shape>, alone: bool, now: Instant) {
        self.gone = true;
        if alone {
            self.sink(now);
            return;
        }
        self.words.retarget(0.0, CONTENT_OUT);
        if self.core {
            return;
        }
        self.left = self.out.value().max(0.01);
        // One still in front of the one above goes back in front of it, its words fading over it.
        self.under |= above.is_some() && self.out.value() > 0.9;
        if let Some(above) = above {
            self.hide_behind(above);
        }
        self.melt();
    }

    fn melt(&mut self) {
        self.out.retarget(0.0, MERGE);
    }

    /// Up as a drop, then out to its size.
    fn rise(&mut self, now: Instant, wait: f32) {
        self.low = COLLAPSED_H.min(self.size.h);
        self.bead.reset(0.0);
        self.room.reset(0.0);
        self.w.reset(self.low);
        self.h.reset(self.low);
        go(&mut self.room, 1.0, SPLIT, now, 0.0);
        go(&mut self.bead, 1.0, SPLIT, now, wait);
        go(&mut self.w, self.size.w, SHAPE_SPRING, now, wait + 0.13);
        go(&mut self.h, self.size.h, SHAPE_SPRING, now, wait + 0.16);
        go(&mut self.words, 1.0, WORDS, now, wait + 0.2);
    }

    /// Back into a drop, and down.
    fn sink(&mut self, now: Instant) {
        self.low = COLLAPSED_H.min(self.size.h);
        self.words.retarget(0.0, CONTENT_OUT);
        self.w.retarget(self.low, SHAPE_SPRING);
        go(&mut self.h, self.low, SHAPE_SPRING, now, 0.03);
        go(&mut self.bead, 0.0, MERGE, now, 0.13);
        go(&mut self.room, 0.0, FOLD, now, 0.16);
    }

    /// Stands `full` tall, those below it where they are.
    fn stand(&mut self, full: f32) {
        let room = self.room.value();
        self.room
            .shift(room * ((self.full + GAP) / (full + GAP) - 1.0));
        self.full = full;
    }

    /// Into the count from as big as it is, counted once it is in when `counts`.
    fn pour(&mut self, alone: bool, now: Instant, counts: bool) {
        if self.pour.is_none() {
            let up = self.bead.value().max(0.0);
            self.w.shift(self.w.value() * (up - 1.0));
            self.h.shift(self.h.value() * (up - 1.0));
            self.bead.reset(1.0);
            self.stand(self.h.value().max(COUNT_H + 1.0));
            if !alone {
                self.room.reset(1.0);
            }
        }
        self.gone = true;
        self.under = false;
        self.low = COUNT_H;
        let pour = self.pour.get_or_insert_with(|| Pour {
            at: Spring::new(0.0, MERGE, 0.0005),
            neck: Neck::new(false),
            counted: false,
        });
        pour.counted = !counts;
        go(&mut pour.at, 1.0, MERGE, now, 0.2);
        self.words.retarget(0.0, CONTENT_OUT);
        self.w.retarget(DROPLET_W, SHAPE_SPRING);
        go(&mut self.h, COUNT_H, SHAPE_SPRING, now, 0.02);
        go(&mut self.room, 0.0, SPLIT, now, 0.2);
    }

    /// Out of the count again.
    fn draw(&mut self, now: Instant, wait: f32) {
        self.gone = false;
        self.stand(self.size.h);
        let pour = self.pour.get_or_insert_with(|| Pour {
            at: Spring::new(1.0, SPLIT, 0.0005),
            neck: Neck::new(true),
            counted: true,
        });
        pour.counted = false;
        go(&mut pour.at, 0.0, SPLIT, now, wait + 0.04);
        go(&mut self.room, 1.0, FOLD, now, wait);
        go(&mut self.w, self.size.w, SHAPE_SPRING, now, wait + 0.22);
        go(&mut self.h, self.size.h, SHAPE_SPRING, now, wait + 0.24);
        go(&mut self.words, 1.0, WORDS, now, wait + 0.34);
    }

    /// One already in the count, to be drawn out of it.
    fn from_count(wanted: &Wanted) -> Self {
        let mut part = Self::new(wanted);
        part.out.reset(1.0);
        part.low = COUNT_H;
        part.room.reset(0.0);
        part.w.reset(DROPLET_W);
        part.h.reset(COUNT_H);
        part
    }

    /// Follows what it holds to a new size.
    fn resize(&mut self, size: Shape) {
        if self.size == size {
            return;
        }
        self.size = size;
        if self.gone {
            return;
        }
        self.stand(size.h);
        self.room.follow(1.0);
        for (spring, to) in [(&mut self.w, size.w), (&mut self.h, size.h)] {
            if self.core {
                spring.reset(to);
            } else if spring.is_held() {
                spring.follow(to);
            } else {
                spring.retarget(to, SHAPE_SPRING);
            }
        }
    }

    /// There to stay, with nothing it holds showing yet.
    fn is_blank(&self) -> bool {
        !self.gone && !self.seen && self.pour.is_none()
    }

    /// How far from its own size to the droplet's it has gathered.
    fn gathered(&self) -> f32 {
        let more = self.full - COUNT_H;
        if more < LITTLE {
            return 0.0;
        }
        share((self.full - self.h.value()) / more)
    }

    fn view(&self, y: f32, [left, top, right, bottom]: [f32; 4]) -> View {
        let half = self.size.w / 2.0;
        View {
            key: self.key.clone(),
            at: (-half, y),
            size: self.size,
            clip: [
                left.max(-half),
                top.max(y),
                right.min(half),
                bottom.min(y + self.size.h),
            ],
            opacity: share(self.words.value()),
            gone: self.gone,
        }
    }
}

/// The count of those there is no room for.
struct Pill {
    /// Its size, 0 to 1, and how far it is tucked into the piece above it.
    bead: Spring,
    tuck: Spring,
    neck: Neck,
    words: Spring,
    out: bool,
    /// The number it last showed, kept as it goes.
    said: usize,
}

impl Pill {
    fn new() -> Self {
        Self {
            bead: Spring::new(0.0, SPLIT, 0.0005),
            tuck: Spring::new(0.0, SPLIT, 0.0005),
            neck: Neck::new(false),
            words: Spring::new(0.0, WORDS, 0.002),
            out: false,
            said: 1,
        }
    }
}

pub struct Pieces {
    parts: Vec<Part>,
    /// Those last followed, with those `lingering` among them.
    followed: Vec<Wanted>,
    /// No longer wanted, but still out until their turn to go, and when the first goes.
    lingering: Vec<SharedString>,
    turn: Option<Instant>,
    /// Those there is no room for, newest first.
    waiting: Vec<SharedString>,
    pill: Pill,
    /// Over a fullscreen window, so the bar is no part of it.
    alone: bool,
    /// How far down the column starts, past what stands at the top.
    drop: Spring,
    /// The bar as last drawn.
    bar: Shape,
    /// The shape the bar takes for the first piece, and one it takes at a later time.
    shape: Option<Shape>,
    next: Option<(Instant, Shape)>,
    glass: Vec<Glass>,
    views: Vec<View>,
    count: Option<Count>,
}

impl Pieces {
    pub fn new() -> Self {
        Self {
            parts: Vec::new(),
            followed: Vec::new(),
            lingering: Vec::new(),
            turn: None,
            waiting: Vec::new(),
            pill: Pill::new(),
            alone: false,
            drop: Spring::new(0.0, FOLD, 0.05),
            bar: Shape { w: 0.0, h: 0.0 },
            shape: None,
            next: None,
            glass: Vec::new(),
            views: Vec::new(),
            count: None,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.parts.is_empty() && self.pill.bead.value() <= 0.0
    }

    /// Whether any is there to stay.
    pub fn is_standing(&self) -> bool {
        self.standing().next().is_some()
    }

    pub fn is_settled(&self) -> bool {
        self.parts.iter().all(Part::is_settled)
            && self.drop.is_settled()
            && self.next.is_none()
            && self.lingering.is_empty()
            && [
                &self.pill.bead,
                &self.pill.tuck,
                &self.pill.neck.spring,
                &self.pill.words,
            ]
            .into_iter()
            .all(Spring::is_settled)
    }

    /// The shape the bar takes for them, or none while they stand without it.
    pub fn shape(&self) -> Option<Shape> {
        self.shape.filter(|_| !self.alone)
    }

    /// The glass of every piece but the bar, from the middle of the column across and its top
    /// down.
    pub fn glass(&self) -> &[Glass] {
        &self.glass
    }

    pub fn views(&self) -> &[View] {
        &self.views
    }

    pub fn count(&self) -> Option<Count> {
        self.count
    }

    pub fn holds(&self, key: &str) -> bool {
        self.parts.iter().any(|part| *part.key == *key)
    }

    fn standing(&self) -> impl Iterator<Item = &Part> {
        self.parts.iter().filter(|part| !part.gone)
    }

    fn lead(&self) -> Option<usize> {
        self.parts.iter().position(|part| !part.gone)
    }

    /// All gone at once.
    pub fn clear(&mut self) {
        *self = Self {
            alone: self.alone,
            bar: self.bar,
            ..Self::new()
        };
    }

    /// They stand without the bar from now on, or with it again, each where it is. The shape the
    /// bar takes at once, if any: below droplets kept at the top the first melts up into the one
    /// there, which is the bar again.
    pub fn stand_alone(&mut self, alone: bool) -> Option<Shape> {
        if self.alone == alone {
            return None;
        }
        self.alone = alone;
        self.next = None;
        self.parts.retain(|part| !part.gone);
        for part in &mut self.parts {
            part.core = false;
            part.under = false;
            part.out.reset(1.0);
            part.bead.reset(1.0);
            if part.pour.is_none() {
                part.room.reset(1.0);
                part.w.retarget(part.size.w, SHAPE_SPRING);
                part.h.retarget(part.size.h, SHAPE_SPRING);
                part.words.retarget(1.0, WORDS);
            }
        }
        if self.pill.out {
            self.pill.said = self.counted().max(1);
        }
        self.pill.tuck.reset(0.0);
        self.pill.bead.reset(if self.pill.out { 1.0 } else { 0.0 });
        let lead = self.lead()?;
        if alone {
            self.shape = None;
            return Some(Shape { w: 0.0, h: 0.0 });
        }
        let lead = &mut self.parts[lead];
        self.shape = Some(lead.size);
        if self.drop.value() > 0.5 {
            lead.out.reset(self.drop.value() / (COLLAPSED_H + GAP));
            lead.melt();
            self.drop.reset(0.0);
            return None;
        }
        lead.core = true;
        lead.pour = None;
        self.shape
    }

    /// They stand without the bar.
    pub fn is_alone(&self) -> bool {
        self.alone
    }

    /// Follows what is `wanted`, top to bottom: those no longer there go, new ones come, and past
    /// the most that queue out at once the oldest wait in the count. Of several that go at once while
    /// others stay the topmost goes first, the others in turn.
    pub fn sync(&mut self, wanted: &[Wanted], now: Instant) {
        let is_wanted = |key: &SharedString| wanted.iter().any(|one| one.key == *key);
        self.lingering.retain(|key| !is_wanted(key));
        if wanted.is_empty() {
            self.lingering.clear();
            self.follow(wanted, now);
            return;
        }
        let going: Vec<SharedString> = self
            .standing()
            .filter(|part| !part.is_blank() && part.pour.is_none())
            .map(|part| part.key.clone())
            .filter(|key| !is_wanted(key) && !self.lingering.contains(key))
            .collect();
        // The last to show stays until another does, however soon it goes after the one before.
        let bare = self.turn.is_some_and(|turn| turn > now)
            && !self
                .standing()
                .any(|part| is_wanted(&part.key) && part.words.value() > 0.5);
        let goes = self.lingering.is_empty() && !going.is_empty() && !bare;
        if goes {
            self.turn = Some(now + TURN);
        }
        let first = usize::from(goes);
        self.lingering.extend(going.into_iter().skip(first));
        let mut all = wanted.to_vec();
        for (at, one) in self.followed.iter().enumerate().rev() {
            if self.lingering.contains(&one.key) {
                let below = self.followed[at + 1..]
                    .iter()
                    .find_map(|below| all.iter().position(|other| other.key == below.key));
                all.insert(below.unwrap_or(all.len()), one.clone());
            }
        }
        self.make_room(&mut all);
        self.follow(&all, now);
    }

    /// None that lingers goes into the count, nor sends one there that is out: it goes right away.
    fn make_room(&mut self, all: &mut Vec<Wanted>) {
        loop {
            let queued = all.iter().enumerate().filter(|(_, one)| one.queues);
            let crowded = queued.skip(MOST).find(|(_, one)| {
                self.lingering.contains(&one.key)
                    || self
                        .standing()
                        .any(|part| part.key == one.key && !part.is_blank())
            });
            let Some((past, _)) = crowded else {
                return;
            };
            let Some(goes) = all[..=past]
                .iter()
                .rposition(|one| self.lingering.contains(&one.key))
            else {
                return;
            };
            let gone = all.remove(goes).key;
            self.lingering.retain(|key| *key != gone);
        }
    }

    /// The next of those lingering goes once it is its turn.
    fn take_turn(&mut self, now: Instant) {
        if self.lingering.is_empty() || self.turn.is_some_and(|turn| turn > now) {
            return;
        }
        let first = self
            .followed
            .iter()
            .position(|one| self.lingering.contains(&one.key));
        let mut all = self.followed.clone();
        match first {
            Some(at) => {
                let gone = all.remove(at).key;
                self.lingering.retain(|key| *key != gone);
            }
            None => self.lingering.clear(),
        }
        self.turn = Some(now + TURN);
        self.follow(&all, now);
    }

    fn follow(&mut self, wanted: &[Wanted], now: Instant) {
        self.followed = wanted.to_vec();
        let mut queued = 0;
        let (shown, waiting): (Vec<&Wanted>, Vec<&Wanted>) = wanted.iter().partition(|one| {
            queued += usize::from(one.queues);
            !one.queues || queued <= MOST
        });
        for one in wanted {
            for part in self.parts.iter_mut().filter(|part| part.key == one.key) {
                part.resize(one.size);
            }
        }
        let had_lead = self.lead();
        let left = self.let_go(wanted, now);
        self.hand_over(&shown);
        let had_lead = had_lead.map(|at| self.parts[at].key.clone());
        let crowded = self
            .standing()
            .any(|part| !part.is_blank() && waiting.iter().any(|one| one.key == part.key));
        for one in &waiting {
            if let Some(at) = self
                .parts
                .iter()
                .position(|part| part.key == one.key && !part.gone)
            {
                let above = self.above(at).map(|part| part.size);
                let part = &mut self.parts[at];
                if part.is_blank() && !part.core {
                    part.leave(above, self.alone, now);
                    continue;
                }
                if part.core {
                    part.split(self.bar, now, 0.0);
                }
                part.pour(self.alone, now, true);
                // What was melting into it goes in along with it.
                let melting = self.parts[at + 1..]
                    .iter_mut()
                    .take_while(|part| part.gone && part.pour.is_none());
                for part in melting.filter(|_| !self.alone) {
                    part.pour(false, now, false);
                }
            }
        }
        let known = std::mem::replace(
            &mut self.waiting,
            waiting.iter().map(|one| one.key.clone()).collect(),
        );
        let others = self.standing().any(|part| !part.is_blank());
        for (at, one) in shown.iter().enumerate() {
            if self
                .parts
                .iter()
                .any(|part| part.key == one.key && !part.gone)
            {
                continue;
            }
            let wait = match (left, self.alone) {
                (true, true) => 0.16,
                (true, false) => 0.06,
                _ => 0.0,
            };
            let place = self.place(&shown, at);
            if let Some(poured) = self
                .parts
                .iter()
                .position(|part| part.key == one.key && part.pour.is_some())
            {
                self.parts[poured].draw(now, wait);
                if poured < place {
                    self.parts[poured..place].rotate_left(1);
                }
                continue;
            }
            if known.contains(&one.key) {
                // Up from below, so past those still on their way out.
                let leaving = self.parts[place..].iter().take_while(|part| part.gone);
                let place = place + leaving.count();
                let mut part = Part::from_count(one);
                part.draw(now, wait);
                self.parts.insert(place, part);
                continue;
            }
            let ahead = self.parts[..place].iter().filter(|part| part.is_blank());
            let after = ahead.count() as f32 * APART;
            let mut part = if self.alone {
                self.come_up(one, (crowded, others), after, now)
            } else {
                let above = self.above(place).map(|part| part.now(self.bar));
                self.come_out(one, above, (crowded, others), after, now)
            };
            // One that had another make room for it keeps its glass, however soon the next comes.
            part.seen = crowded;
            self.parts.insert(place, part);
        }
        self.close_up();
        self.follow_lead(had_lead, crowded, now);
        self.follow_count(now, if left && self.alone { 0.16 } else { 0.0 });
    }

    /// The one standing nearest above this place.
    fn above(&self, place: usize) -> Option<&Part> {
        self.parts[..place].iter().rev().find(|part| !part.gone)
    }

    /// The room one that sank left closes for those below it; with none there it stays, so several
    /// that go at once each sink where they are.
    fn close_up(&mut self) {
        if !self.alone {
            return;
        }
        let last = self
            .parts
            .iter()
            .rposition(|part| !part.gone || part.pour.is_some());
        let more = !self.waiting.is_empty();
        for (at, part) in self.parts.iter_mut().enumerate() {
            if !part.gone || part.pour.is_some() {
                continue;
            }
            if more || last.is_some_and(|last| at < last) {
                if part.room.target() != 0.0 {
                    part.room.retarget(0.0, FOLD);
                }
            } else if part.room.is_held() {
                part.room.retarget(1.0, SPLIT);
            }
        }
    }

    /// Several that come at once share the glass on its way: what nobody has seen anything on yet
    /// is for the topmost of those `shown` that are still to be seen, not for whichever came first.
    fn hand_over(&mut self, shown: &[&Wanted]) {
        let is_seen = |key: &SharedString| {
            self.waiting.contains(key)
                || self
                    .parts
                    .iter()
                    .any(|part| part.key == *key && !part.is_blank())
        };
        let mut above = 0;
        let mut unseen = Vec::new();
        for one in shown {
            if is_seen(&one.key) {
                above += 1;
            } else {
                unseen.push((above, *one));
            }
        }
        let mut unseen = unseen.into_iter().peekable();
        let mut above = 0;
        let only = self.parts.iter().all(Part::is_blank);
        for part in self.parts.iter_mut().filter(|part| !part.gone) {
            if !part.is_blank() {
                above += usize::from(shown.iter().any(|one| one.key == part.key));
                continue;
            }
            while unseen.next_if(|(at, _)| *at < above).is_some() {}
            if let Some((_, one)) = unseen.next_if(|(at, _)| *at == above) {
                part.key = one.key.clone();
                part.resize(one.size);
            }
            if only {
                part.room.reset(1.0);
            }
        }
    }

    /// Where among the parts the one `at` this place of those `shown` goes.
    fn place(&self, shown: &[&Wanted], at: usize) -> usize {
        shown[..at]
            .iter()
            .rev()
            .find_map(|above| {
                self.parts
                    .iter()
                    .position(|part| part.key == above.key && !part.gone)
            })
            .map_or(0, |above| above + 1)
    }

    /// Those not `wanted` go; whether any did.
    fn let_go(&mut self, wanted: &[Wanted], now: Instant) -> bool {
        let mut left = false;
        let mut above = None;
        for part in self.parts.iter_mut().filter(|part| !part.gone) {
            let above = above.replace(part.size);
            if wanted.iter().any(|one| one.key == part.key) {
                continue;
            }
            left = true;
            if part.pour.is_some() {
                part.pour(self.alone, now, false);
            } else {
                part.leave(above, self.alone, now);
            }
        }
        left
    }

    fn come_up(
        &self,
        one: &Wanted,
        (crowded, others): (bool, bool),
        after: f32,
        now: Instant,
    ) -> Part {
        let mut part = Part::new(one);
        let wait = match (crowded, others) {
            (true, _) => 0.32,
            (_, true) => 0.12,
            _ => 0.0,
        };
        part.rise(now, wait + after);
        if self.parts.iter().all(Part::is_blank) {
            part.room.reset(1.0);
        } else if crowded {
            go(&mut part.room, 1.0, SPLIT, now, 0.2);
        }
        part
    }

    fn come_out(
        &mut self,
        one: &Wanted,
        above: Option<Shape>,
        (crowded, others): (bool, bool),
        after: f32,
        now: Instant,
    ) -> Part {
        let wait = if crowded { 0.2 } else { 0.0 };
        let mut part = Part::new(one);
        let Some(above) = above else {
            part.core = true;
            go(
                &mut part.words,
                1.0,
                WORDS,
                now,
                wait + if others { 0.03 } else { 0.12 },
            );
            if let Some(old) = self.lead() {
                let old = &mut self.parts[old];
                old.under = false;
                old.split(self.bar, now, wait);
            }
            return part;
        };
        part.under = true;
        part.hide_behind(above);
        part.w.reset(part.w.target());
        part.h.reset(part.h.target());
        // A wider one spreads only once it is clear, so none of it sticks out at the sides.
        let clear = if one.size.w > above.w { CLEAR } else { 0.0 };
        go(
            &mut part.w,
            one.size.w,
            SHAPE_SPRING,
            now,
            wait + after + clear,
        );
        go(&mut part.h, one.size.h, SHAPE_SPRING, now, wait + after);
        part.split(self.bar, now, wait + after);
        go(&mut part.words, 1.0, WORDS, now, wait + after + 0.03);
        part
    }

    /// The first one standing is the bar's own glass: the next melts up into it as that one goes.
    fn follow_lead(&mut self, had: Option<SharedString>, crowded: bool, now: Instant) {
        if self.alone {
            self.shape = None;
            return;
        }
        let Some(at) = self.lead() else {
            self.next = None;
            return;
        };
        let lead = &mut self.parts[at];
        if !lead.core && lead.out.target() != 0.0 {
            lead.under = false;
            lead.melt();
        }
        let size = lead.size;
        let swaps = had.as_ref().is_some_and(|had| *had != lead.key);
        if crowded && swaps {
            self.next = Some((now + Duration::from_millis(200), size));
        } else if self.next.is_none() || swaps {
            self.next = None;
            self.shape = Some(size);
        } else if let Some((_, next)) = &mut self.next {
            *next = size;
        }
    }

    fn pouring(&self) -> bool {
        self.parts
            .iter()
            .any(|part| part.gone && part.pour.is_some())
    }

    /// How many are in the count now.
    fn counted(&self) -> usize {
        self.waiting
            .iter()
            .filter(|key| {
                !self.parts.iter().any(|part| {
                    part.key == **key && part.pour.as_ref().is_some_and(|pour| !pour.counted)
                })
            })
            .count()
    }

    /// The count comes after those on their way in, unless one pours into it already, and stays
    /// until the last one drawn out of it is clear, if one is.
    fn follow_count(&mut self, now: Instant, wait: f32) {
        let wants = !self.waiting.is_empty() || self.pouring();
        let counted = self.counted();
        let drawn = self.parts.iter().any(|part| part.pour.is_some());
        let clear = |after: f32| if drawn { wait + after } else { 0.0 };
        let pouring = self.pouring();
        let blank = self.parts.iter().filter(|part| part.is_blank()).count();
        let turn = if pouring { 0.0 } else { blank as f32 * APART };
        let pill = &mut self.pill;
        let hurries = pouring && (pill.bead.is_held() || pill.tuck.is_held());
        if wants && (!pill.out || hurries) {
            if self.alone {
                pill.tuck.reset(0.0);
                go(&mut pill.bead, 1.0, SPLIT, now, turn);
            } else {
                if pill.bead.value() < 0.5 {
                    pill.bead.reset(1.0);
                    pill.tuck.reset(1.0);
                    pill.neck = Neck::new(true);
                }
                go(&mut pill.tuck, 0.0, SPLIT, now, turn);
            }
        } else if !wants && pill.out {
            go(&mut pill.words, 0.0, CONTENT_OUT, now, clear(0.0));
            if self.alone {
                go(&mut pill.bead, 0.0, MERGE, now, clear(0.3));
            } else {
                go(&mut pill.tuck, 1.0, MERGE, now, clear(0.55));
            }
        }
        pill.out = wants;
        if wants && counted > 0 {
            pill.said = counted;
            if pill.words.target() != 1.0 || hurries {
                let after = if self.alone && turn > 0.0 { 0.2 } else { 0.0 };
                go(&mut pill.words, 1.0, WORDS, now, turn + after);
            }
        }
    }

    /// Moves on by `dt`, starting `drop` down.
    pub fn advance(&mut self, dt: f32, drop: f32, now: Instant) {
        self.take_turn(now);
        if self.is_empty() {
            self.drop.reset(drop);
        } else if self.drop.target() != drop {
            self.drop.retarget(drop, FOLD);
        }
        self.drop.advance(dt, now);
        if let Some((_, shape)) = self.next.take_if(|(at, _)| *at <= now) {
            self.shape = Some(shape);
        }
        let pill = &mut self.pill;
        for spring in [
            &mut pill.bead,
            &mut pill.tuck,
            &mut pill.neck.spring,
            &mut pill.words,
        ] {
            spring.advance(dt, now);
        }
        if pill.tuck.target() == 1.0 && !pill.tuck.is_held() && pill.tuck.value() > 0.995 {
            pill.tuck.reset(1.0);
            pill.bead.reset(0.0);
        }
        let mut knocked = false;
        for part in &mut self.parts {
            for spring in part.springs() {
                spring.advance(dt, now);
            }
            part.seen |= part.words.value() > 0.02;
            let done = part.h.is_settled() && part.w.is_settled() && part.room.is_settled();
            let Some(pour) = &mut part.pour else {
                continue;
            };
            if part.gone && !pour.counted && pour.at.value() > 0.8 {
                pour.counted = true;
                knocked = true;
            }
            if !part.gone && done && pour.at.is_settled() {
                part.pour = None;
            }
        }
        if knocked {
            self.pill.bead.kick(KNOCK);
            self.follow_count(now, 0.0);
        }
        if let Some(at) = self.lead()
            && !self.alone
        {
            let lead = &mut self.parts[at];
            if !lead.core
                && lead.pour.is_none()
                && lead.out.target() == 0.0
                && lead.out.value() < 0.002
            {
                lead.core = true;
            }
        }
        let alone = self.alone;
        let before = self.parts.len();
        let sunk = |part: &Part| !part.bead.is_held() && part.bead.value() < 0.01;
        let last = if self.pill.bead.value() > 0.0 {
            Some(before)
        } else {
            self.parts
                .iter()
                .rposition(|part| !part.gone || part.pour.is_some() || !sunk(part))
        };
        let mut index = 0;
        self.parts.retain(|part| {
            let below = last.is_some_and(|last| index < last);
            index += 1;
            let done = match &part.pour {
                Some(pour) => pour.at.is_settled() && part.room.is_settled(),
                None if alone => sunk(part) && (!below || part.room.value() < 0.003),
                None if part.core => part.words.value() < 0.01,
                None => {
                    part.out.value() < 0.003
                        && part.out.target() == 0.0
                        && part.words.value() < 0.01
                }
            };
            !(part.gone && done)
        });
        if self.parts.len() != before && self.pill.out {
            self.follow_count(now, 0.0);
        }
    }

    /// Works out where everything is this frame, the bar now `bar` big.
    pub fn pose(&mut self, bar: Shape) {
        self.bar = bar;
        self.glass.clear();
        self.views.clear();
        let foot = if self.alone {
            self.pose_alone()
        } else {
            self.pose_off(bar)
        };
        self.pose_count(foot);
        for view in &mut self.views {
            view.gone |= self.lingering.contains(&view.key);
        }
    }

    /// Off the bar, each out from the one above it; how far down the last one reaches, with those
    /// that pour and where each stands.
    fn pose_off(&mut self, bar: Shape) -> (f32, Vec<(usize, f32)>) {
        let top = self.drop.value();
        let over = self
            .parts
            .iter()
            .find(|part| !part.core && !part.under && !part.gone)
            .map(|part| part.out.value());
        let (mut y, mut h) = (top, bar.h);
        let mut above = bar;
        let mut pouring = Vec::new();
        let mut upper: Option<usize> = None;
        let mut foot = top + bar.h;
        for (index, part) in self.parts.iter_mut().enumerate() {
            let half = bar.w / 2.0;
            if part.core {
                // What slides out from under it lies over it until it is clear.
                let foot = over.map_or(f32::INFINITY, |out| top + out * (bar.h + GAP));
                let clip = [-half, top, half, foot.min(top + bar.h)];
                self.views.push(part.view(top, clip));
                continue;
            }
            let out = part.out.value();
            let at = y + out * (h + GAP);
            if part.pour.is_some() {
                pouring.push((index, at));
                // As much in the way of those below it as it still has room.
                let room = part.room.value();
                y = mix(y, at, room);
                h = mix(h, mix(h, part.full, share(out)), room);
                above = Shape {
                    w: mix(above.w, part.w.value(), share(room)),
                    h: mix(above.h, part.h.value(), share(room)),
                };
                continue;
            }
            let gap = at - y - h;
            let hold = part.film.hold(gap, part.out.target() == 0.0, FILM_SNAP);
            let (mut wide, mut tall) = (part.w.value(), part.h.value());
            if part.gone {
                // Down to the one above as it is now, so nothing is left of it once it is in.
                let still = share(out / part.left);
                wide = wide.min(mix(above.w, wide, still));
                tall = tall.min(mix(above.h, tall, still));
            }
            above = Shape { w: wide, h: tall };
            self.glass.push(Glass {
                rect: [-wide / 2.0, at, wide, tall],
                radius: RADIUS,
                blend: FILM_BLEND * hold * share((gap + 6.0) / 6.0),
                join: Join::Film,
            });
            let uncovered = if part.under { foot.max(y + h) } else { at };
            foot = at + tall;
            let clip = [-wide / 2.0, uncovered, wide / 2.0, at + tall];
            if !part.gone {
                // Likewise one still sliding out from in front of another.
                if !part.under
                    && let Some(upper) = upper
                {
                    let clip = &mut self.views[upper].clip;
                    clip[3] = clip[3].min(at).max(clip[1]);
                }
                upper = Some(self.views.len());
            }
            self.views.push(part.view(at, clip));
            y = at;
            h = mix(h, tall, share(out));
        }
        (y + h, pouring)
    }

    /// Without the bar, each a drop of its own at its place in the column.
    fn pose_alone(&mut self) -> (f32, Vec<(usize, f32)>) {
        let mut slot = self.drop.value();
        let mut above: Option<f32> = None;
        let mut pouring = Vec::new();
        for (index, part) in self.parts.iter().enumerate() {
            if part.pour.is_some() {
                pouring.push((index, slot));
                slot += part.room.value() * (part.full + GAP);
                continue;
            }
            let up = part.bead.value().max(0.0);
            let (w, h) = (part.w.value() * up, part.h.value() * up);
            let y = slot + part.low / 2.0 * (1.0 - up);
            let gap = above.map_or(f32::INFINITY, |above| y - above);
            if up > 0.02 {
                let near = share((gap + 8.0) / 6.0) * share((6.0 - gap) / 4.0);
                self.glass.push(Glass {
                    rect: [-w / 2.0, y, w, h],
                    radius: mix(
                        part.low / 2.0,
                        RADIUS.min(part.size.h / 2.0),
                        share((part.h.value() - part.low) / ROUNDED_AT),
                    ),
                    blend: DROP_BLEND * near,
                    join: Join::Piece,
                });
                above = Some(y + h);
            }
            self.views
                .push(part.view(slot, [-w / 2.0, y, w / 2.0, y + h]));
            slot += part.room.value() * (part.full + GAP);
        }
        (slot - GAP, pouring)
    }

    /// The count below the last one, and those pouring into it or coming out of it.
    fn pose_count(&mut self, (foot, pouring): (f32, Vec<(usize, f32)>)) {
        let slot = foot + GAP;
        let size = self.pill.bead.value().max(0.0);
        let top = slot - (COUNT_H + GAP) * self.pill.tuck.value();
        let mut last = foot;
        if size > 0.02 {
            self.glass.push(Glass {
                rect: [
                    -COUNT_W / 2.0 * size,
                    top + COUNT_H / 2.0 * (1.0 - size),
                    COUNT_W * size,
                    COUNT_H * size,
                ],
                radius: COUNT_H / 2.0 * size,
                blend: 0.0,
                join: Join::Piece,
            });
        }
        for (index, at) in pouring {
            let part = &mut self.parts[index];
            let gathered = part.gathered();
            let (w, h) = (part.w.value(), part.h.value());
            let Some(pour) = &mut part.pour else {
                continue;
            };
            let within = pour.at.value();
            let over = mix(at + part.full, slot - DROPLET_OVER, gathered) - h;
            let y = mix(over, slot + COUNT_H / 2.0 - h / 2.0, within);
            let gap = top - y - h;
            let nearing = part.gone && within > 0.02;
            let hold = pour.neck.hold(gap, nearing, SNAP);
            let blend = if size > 0.5 && gap < 0.0 {
                DROPLET_BLEND * hold * share((top - y) / 8.0) * share(-gap / 3.0)
            } else {
                0.0
            };
            self.glass.push(Glass {
                rect: [-w / 2.0, y, w, h],
                radius: mix(COUNT_H / 2.0, RADIUS, share((h - COUNT_H) / ROUNDED_AT)),
                blend,
                join: Join::Aside,
            });
            self.glass.extend(thread(y + h, top, hold));
            let part = &self.parts[index];
            let clip = [-w / 2.0, y, w / 2.0, y + h];
            self.views.push(part.view(y + h - part.full, clip));
            last = y + h;
        }
        if !self.alone && size > 0.5 {
            let nearing = self.pill.tuck.target() == 1.0 && !self.pill.tuck.is_held();
            let hold = self.pill.neck.hold(top - last, nearing, SNAP);
            self.glass.extend(thread(last, top, hold));
        }
        let opacity = share(self.pill.words.value()) * share(size);
        self.count = (opacity > 0.001).then_some(Count {
            count: self.pill.said,
            at: (-COUNT_W / 2.0, top),
            clip: [
                -COUNT_W / 2.0 * share(size),
                top + COUNT_H / 2.0 * (1.0 - share(size)),
                COUNT_W / 2.0 * share(size),
                top + COUNT_H / 2.0 * (1.0 + share(size)),
            ],
            opacity,
        });
    }
}

/// The thread between what ends at `from` and what starts at `to`, held this firmly.
fn thread(from: f32, to: f32, hold: f32) -> Option<Glass> {
    let gap = to - from;
    let parted = share(gap / SNAP);
    let half = hold * THREAD * COUNT_H / 2.0 * (1.0 - parted * parted * (3.0 - 2.0 * parted));
    (gap > 0.05 && half > 0.2).then_some(Glass {
        rect: [-half, from - half - 2.0, 2.0 * half, gap + 2.0 * half + 4.0],
        radius: half,
        blend: THREAD_BLEND,
        join: Join::All,
    })
}

#[cfg(test)]
#[path = "pieces_test.rs"]
mod tests;
