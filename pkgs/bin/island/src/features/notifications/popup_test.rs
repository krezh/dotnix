//! The pop-ups' turns and the motion of their glass together, through whatever may happen to them.

use std::{
    collections::BTreeMap,
    time::{Duration, Instant, SystemTime},
};

use super::super::{
    notification::{Expire, Notification},
    toasts::Toasts,
};
use crate::{
    components::measure::Measure,
    spring::Spring,
    stage::{COLLAPSED_H, MOST, PIECE_GAP, Pieces, SHAPE_SPRING, Shape, View, Wanted},
};

const BAR: Shape = Shape {
    w: 300.0,
    h: COLLAPSED_H,
};
const WIDE: f32 = 520.0;
const FALLBACK: Duration = Duration::from_secs(5);

struct Dice(u64);

impl Dice {
    fn roll(&mut self, most: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % most
    }

    fn within(&mut self, from: f32, to: f32) -> f32 {
        from + (to - from) * self.roll(1000) as f32 / 1000.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Trickle,
    Bursts,
    Closes,
    Clicks,
    Changes,
    Critical,
    Question,
    Fullscreen,
    Panel,
    Hover,
    Mixed,
}

const KINDS: [Kind; 11] = [
    Kind::Trickle,
    Kind::Bursts,
    Kind::Closes,
    Kind::Clicks,
    Kind::Changes,
    Kind::Critical,
    Kind::Question,
    Kind::Fullscreen,
    Kind::Panel,
    Kind::Hover,
    Kind::Mixed,
];

struct Scene {
    toasts: Toasts,
    pieces: Pieces,
    w: Spring,
    h: Spring,
    now: Instant,
    fullscreen: bool,
    question: bool,
    panel: bool,
    open: bool,
    stale: bool,
    next: u32,
    wanted: Vec<Wanted>,
    /// How long nothing could be read though there was something to all along.
    unread: f32,
    blank: BTreeMap<String, f32>,
    over: f32,
    quiet: f32,
    worst: BTreeMap<&'static str, (f32, f32)>,
    time: f32,
}

fn notification(id: u32, lines: usize, critical: bool) -> Notification {
    Notification {
        id,
        app: "App".to_owned(),
        summary: "Hello".to_owned(),
        body: "x".repeat(lines),
        critical,
        icon: None,
        image: None,
        lead: None,
        transient: false,
        resident: false,
        expire: Expire::Default,
        actions: Vec::new(),
        received: SystemTime::now(),
        posted: None,
    }
}

impl Scene {
    fn new(fullscreen: bool) -> Self {
        let mut pieces = Pieces::new();
        pieces.stand_alone(fullscreen);
        let size = if fullscreen {
            Shape { w: 0.0, h: 0.0 }
        } else {
            BAR
        };
        Self {
            toasts: Toasts::default(),
            pieces,
            w: Spring::new(size.w, SHAPE_SPRING, 0.1),
            h: Spring::new(size.h, SHAPE_SPRING, 0.1),
            now: Instant::now(),
            fullscreen,
            question: false,
            panel: false,
            open: false,
            stale: false,
            next: 1,
            wanted: Vec::new(),
            unread: 0.0,
            blank: BTreeMap::new(),
            over: 0.0,
            quiet: 0.0,
            worst: BTreeMap::new(),
            time: 0.0,
        }
    }

    fn come(&mut self, lines: usize, critical: bool) {
        let id = self.next;
        self.next += 1;
        self.toasts
            .show(notification(id, lines, critical), FALLBACK, self.now);
        self.changed();
    }

    fn change(&mut self, at: usize, lines: usize) {
        let card = self.toasts.all().nth(at);
        let Some(id) = card.map(|card| card.notification.id) else {
            return;
        };
        self.toasts
            .show(notification(id, lines, false), FALLBACK, self.now);
        self.changed();
    }

    fn close(&mut self, at: usize) {
        let id = self.toasts.all().nth(at).map(|card| card.id);
        if let Some(id) = id {
            self.toasts.dismiss(id, self.now);
            self.changed();
        }
    }

    fn changed(&mut self) {
        self.stale = true;
        self.quiet = 0.0;
        let open = !self.panel && (self.question || !self.toasts.is_empty());
        if open != self.open {
            self.open = open;
            self.toasts.set_shown(open, self.now);
        }
    }

    fn ask(&mut self) {
        self.question = !self.question;
        self.changed();
    }

    fn turn_panel(&mut self) {
        self.panel = !self.panel;
        self.changed();
    }

    fn flip(&mut self) {
        self.fullscreen = !self.fullscreen;
        self.quiet = 0.0;
    }

    /// Whether any is left that goes by itself.
    fn passing(&self) -> bool {
        self.toasts.all().any(|card| !card.notification.critical)
            && self
                .toasts
                .cards()
                .iter()
                .take(MOST)
                .any(|card| !card.notification.critical)
    }

    fn note(&mut self, what: &'static str, size: f32) {
        let time = self.time;
        let worst = self.worst.entry(what).or_insert((0.0, 0.0));
        if size > worst.0 {
            *worst = (size, time);
        }
    }

    /// As much of the screen as the glass covers.
    fn area(&self) -> f32 {
        let own = (!self.fullscreen)
            .then(|| [-self.w.value() / 2.0, 0.0, self.w.value(), self.h.value()]);
        let rects: Vec<[f32; 4]> = self
            .pieces
            .glass()
            .iter()
            .map(|piece| piece.rect)
            .chain(own)
            .collect();
        (0..400)
            .map(|row| {
                let y = row as f32 * 2.0;
                let wide = rects
                    .iter()
                    .filter(|[_, top, _, h]| *top <= y && y < top + h)
                    .map(|rect| rect[2]);
                2.0 * wide.fold(0.0, f32::max)
            })
            .sum()
    }

    fn step(&mut self, dt: f32) {
        self.now += Duration::from_secs_f32(dt);
        self.time += dt;
        self.quiet += dt;
        let motion = dt.min(0.05);
        if self.toasts.due().is_some_and(|due| due <= self.now) {
            self.toasts.admit(self.now);
            for id in self.toasts.expired(self.now) {
                self.toasts.dismiss(id, self.now);
            }
            self.changed();
        }
        let before: Vec<View> = self.pieces.views().to_vec();
        let area = self.area();
        let had = self.wanted.len();

        self.pieces.advance(motion, 0.0, self.now);
        self.w.advance(motion, self.now);
        self.h.advance(motion, self.now);
        let lines = |text: &str, _: f32, _: f32| text.len().min(5);
        self.stale |= self.toasts.measure(&Measure::new(&lines), self.now);
        let flipped = self.pieces.is_alone() != self.fullscreen;
        if flipped && let Some(shape) = self.pieces.stand_alone(self.fullscreen) {
            self.w.reset(shape.w);
            self.h.reset(shape.h);
        }
        if self.open && std::mem::take(&mut self.stale) {
            self.wanted = self
                .question
                .then(|| Wanted {
                    key: "question".into(),
                    size: Shape { w: 400.0, h: 110.0 },
                    queues: false,
                })
                .into_iter()
                .chain(self.toasts.cards().iter().map(|card| Wanted {
                    key: format!("toast-{}", card.id).into(),
                    size: Shape {
                        w: WIDE,
                        h: card.height().ceil(),
                    },
                    queues: true,
                }))
                .collect();
            self.pieces.sync(&self.wanted, self.now);
        } else if !self.open && self.pieces.is_standing() {
            self.wanted.clear();
            self.pieces.sync(&[], self.now);
        }
        let shape = if self.fullscreen {
            Shape { w: 0.0, h: 0.0 }
        } else if self.open {
            self.pieces.shape().unwrap_or(BAR)
        } else {
            BAR
        };
        if self.w.target() != shape.w {
            self.w.retarget(shape.w, SHAPE_SPRING);
        }
        if self.h.target() != shape.h {
            self.h.retarget(shape.h, SHAPE_SPRING);
        }
        self.pieces.pose(Shape {
            w: self.w.value(),
            h: self.h.value(),
        });
        if !flipped {
            self.look(dt, &before, area, had);
        }
    }

    fn look(&mut self, dt: f32, before: &[View], area: f32, had: usize) {
        let views: Vec<View> = self.pieces.views().to_vec();
        for piece in self.pieces.glass() {
            assert!(piece.rect.iter().all(|part| part.is_finite()));
            assert!(
                piece.rect[2] >= -0.01 && piece.rect[3] >= -0.01,
                "{:?}",
                piece.rect
            );
        }
        let pace = 1.0 / (dt.min(0.05) * 144.0);
        for view in &views {
            // One asked for again while it still goes is there twice.
            if views.iter().filter(|other| other.key == view.key).count() > 1 {
                continue;
            }
            let same = |was: &&View| was.key == view.key && was.gone == view.gone;
            let Some(was) = before.iter().find(same) else {
                if view.opacity > 0.3 && !before.iter().any(|was| was.key == view.key) {
                    self.note("words out of nowhere", view.opacity);
                }
                continue;
            };
            if view.opacity > 0.05 && was.opacity > 0.05 {
                self.note("jump", (view.at.1 - was.at.1).abs() * pace);
                self.note("blink", (view.opacity - was.opacity).abs() * pace);
                let wide = |view: &View| view.clip[2] - view.clip[0];
                self.note("width jump", (wide(view) - wide(was)).abs() * pace);
            }
        }
        for was in before {
            if was.opacity > 0.3 && !views.iter().any(|view| view.key == was.key) {
                self.note("words cut off", was.opacity);
            }
        }
        let covered = (self.area() - area).abs() * pace;
        self.note("glass pops", covered / 1000.0);

        let mut over = 0.0_f32;
        for (at, a) in views.iter().enumerate() {
            for b in &views[at + 1..] {
                let both = a.opacity.min(b.opacity);
                let shared = a.clip[3].min(b.clip[3]) - a.clip[1].max(b.clip[1]);
                let across = a.clip[2].min(b.clip[2]) - a.clip[0].max(b.clip[0]);
                if both > 0.35 && across > 60.0 {
                    over = over.max(shared);
                }
            }
        }
        self.over = if over > 14.0 { self.over + dt } else { 0.0 };
        self.note("words over words", self.over);

        let mut last = f32::MIN;
        for one in self.wanted.clone() {
            let shows = |view: &&View| view.key == one.key && !view.gone && view.opacity > 0.2;
            let Some(view) = views.iter().find(shows) else {
                continue;
            };
            if view.at.1 < last - 2.0 {
                self.note("out of order", last - view.at.1);
            }
            last = view.at.1;
        }

        let readable = views
            .iter()
            .any(|view| view.opacity > 0.4 && view.clip[2] - view.clip[0] > 200.0);
        let long = had > 0 && !self.wanted.is_empty() && self.open;
        self.unread = if long && !readable {
            self.unread + dt
        } else {
            0.0
        };
        self.note("nothing to read", self.unread);

        for view in &views {
            let wide = view.clip[2] - view.clip[0] > 300.0 && view.clip[3] - view.clip[1] > 30.0;
            let blank = self.blank.entry(view.key.to_string()).or_default();
            *blank = if wide && view.opacity < 0.1 && !view.gone {
                *blank + dt
            } else {
                0.0
            };
            let blank = *blank;
            self.note("empty glass", blank);
        }
        if !self.pieces.is_settled() {
            let quiet = self.quiet;
            self.note("slow to rest", quiet);
        }
    }

    /// At rest each is whole at its place.
    fn check_rest(&mut self) -> Result<(), String> {
        let mut y = 0.0;
        let mut queued = 0;
        let views = self.pieces.views().to_vec();
        for one in &self.wanted {
            queued += usize::from(one.queues);
            if one.queues && queued > MOST {
                continue;
            }
            let Some(view) = views.iter().find(|view| view.key == one.key) else {
                return Err(format!("{} is missing", one.key));
            };
            if (view.at.1 - y).abs() > 0.5 || view.opacity < 0.99 || view.gone {
                return Err(format!("{view:?} should be at {y}"));
            }
            y += one.size.h + PIECE_GAP;
        }
        let waiting = queued.saturating_sub(MOST);
        let counted = self.pieces.count().map_or(0, |count| count.count);
        if counted != waiting {
            return Err(format!("{counted} counted, not {waiting}"));
        }
        if !self.pieces.is_settled() {
            return Err("still moving".to_owned());
        }
        Ok(())
    }

    fn happen(&mut self, kind: Kind, dice: &mut Dice) {
        let lines = [1, 1, 1, 3, 5][dice.roll(5) as usize];
        let count = self.toasts.all().count() as u64;
        match kind {
            Kind::Trickle => self.come(lines, false),
            Kind::Bursts => {
                for _ in 0..=dice.roll(9) {
                    let lines = [1, 1, 5][dice.roll(3) as usize];
                    self.come(lines, false);
                }
            }
            Kind::Closes if count > 2 && dice.roll(2) == 0 => {
                for _ in 0..=dice.roll(5) {
                    let count = self.toasts.all().count() as u64;
                    self.close(dice.roll(count.max(1)) as usize);
                    // Each asked for on its own, so they may come a frame or more apart.
                    for _ in 0..dice.roll(3) {
                        self.step(1.0 / 144.0);
                    }
                }
            }
            Kind::Clicks if count > 0 && dice.roll(3) > 0 => {
                self.close(dice.roll(count.min(3)) as usize);
            }
            Kind::Changes if count > 0 && dice.roll(2) == 0 => {
                self.change(dice.roll(count.min(4)) as usize, lines);
            }
            Kind::Critical => self.come(lines, dice.roll(3) == 0),
            Kind::Question if dice.roll(2) == 0 => self.ask(),
            Kind::Fullscreen if dice.roll(3) == 0 => self.flip(),
            Kind::Panel if dice.roll(3) == 0 => self.turn_panel(),
            Kind::Hover if dice.roll(2) == 0 => {
                self.toasts.set_pointer(dice.roll(2) == 0, self.now);
            }
            Kind::Mixed => {
                let kind = KINDS[dice.roll(10) as usize];
                self.happen(kind, dice);
            }
            _ => {
                for _ in 0..=dice.roll(3) {
                    self.come(lines, false);
                }
            }
        }
    }
}

#[test]
fn whatever_happens_it_moves_smoothly() {
    let mut worst: BTreeMap<(&'static str, Kind, bool), (f32, String)> = BTreeMap::new();
    let mut wrong = Vec::new();
    for kind in KINDS {
        for seed in 0..SEEDS {
            let fullscreen = seed % 2 == 0;
            let mut dice = Dice((seed + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
            let mut scene = Scene::new(fullscreen);
            let paces = [1.0 / 144.0, 1.0 / 60.0, 1.0 / 240.0];
            let pace = paces[(seed / 2 % 3) as usize];
            let stutters = seed % 5 == 4;
            for _ in 0..14 {
                scene.happen(kind, &mut dice);
                let gap = [0.02, 0.12, 0.4, 1.2, 3.0][dice.roll(5) as usize];
                let until = scene.time + dice.within(gap * 0.5, gap * 1.5);
                while scene.time < until {
                    let late = stutters && dice.roll(60) == 0;
                    scene.step(if late { 0.12 } else { pace });
                }
            }
            if scene.panel {
                scene.turn_panel();
            }
            scene.toasts.set_pointer(true, scene.now);
            for _ in 0..1000 {
                scene.step(1.0 / 144.0);
            }
            if let Err(error) = scene.check_rest() {
                wrong.push(format!("{kind:?} seed {seed}: {error}"));
            }
            scene.toasts.set_pointer(false, scene.now);
            let most = 60.0 + 12.0 * scene.toasts.all().count() as f32;
            let until = scene.time + most;
            let seen = scene.worst.clone();
            while seed % 8 == 0 && scene.time < until && scene.passing() {
                scene.step(0.05);
            }
            if seed % 8 == 0 && scene.passing() {
                wrong.push(format!("{kind:?} seed {seed}: some never went"));
            }
            scene.worst = seen;
            for (what, (size, at)) in &scene.worst {
                let entry = worst.entry((what, kind, fullscreen)).or_default();
                if *size > entry.0 {
                    *entry = (*size, format!("seed {seed} at {at:.2}"));
                }
            }
        }
    }
    for ((what, kind, fullscreen), (size, at)) in &worst {
        let limit = LIMITS.iter().find(|(name, _)| name == what);
        if limit.is_none_or(|(_, limit)| size > limit) {
            wrong.push(format!(
                "{what} {size:.2}, {kind:?} {at}, fullscreen {fullscreen}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

const SEEDS: u64 = 24;
/// The most of each: pixels a frame at 144 a second for what moves, thousands of them for the glass
/// all in all, a share of whole for what fades, seconds for the rest.
const LIMITS: [(&str, f32); 11] = [
    ("jump", 26.0),
    ("width jump", 36.0),
    ("glass pops", 20.0),
    ("blink", 0.1),
    ("words out of nowhere", 0.0),
    ("words cut off", 0.0),
    ("words over words", 0.2),
    ("out of order", 0.0),
    ("nothing to read", 0.7),
    ("empty glass", 0.5),
    ("slow to rest", 2.5),
];
