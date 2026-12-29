//! A soft character showing a mood: a squircle of jelly that blinks, looks about, hops, wobbles,
//! and acts out what the AI is doing without icon badges. [`Body`] moves it, one per island;
//! [`mascot`] draws a [`Pose`] of it at any size.

use std::{
    f32::consts::{PI, TAU},
    rc::Rc,
    time::{Duration, Instant},
};

use super::props::{self, Frame, color, curve, ellipse, fill, mix, stroke, white};
use crate::{
    drawing::{Color, Drawing, Shape},
    math::{self, rgb, smooth},
    panel::Mark,
    spring::{Spring, SpringConfig},
    theme::{CRUST, GREEN, LAVENDER, OVERLAY1, OVERLAY2, PINK, YELLOW},
};

const SQUASH: SpringConfig = SpringConfig::new(320.0, 14.0, 1.0);
const LOOK: SpringConfig = SpringConfig::new(140.0, 18.0, 1.0);
const SOFT: SpringConfig = SpringConfig::new(160.0, 20.0, 1.0);
const LID: SpringConfig = SpringConfig::new(60.0, 14.0, 1.0);
const POP: SpringConfig = SpringConfig::new(220.0, 16.0, 1.0);
const PROP: SpringConfig = SpringConfig::new(200.0, 16.0, 1.0);
const FRAME_FIT: SpringConfig = SpringConfig::new(140.0, 18.0, 1.0);
const DOZE: SpringConfig = SpringConfig::new(12.0, 7.0, 1.0);
const TILT: SpringConfig = SpringConfig::new(110.0, 9.0, 1.0);
const FACE: SpringConfig = SpringConfig::new(240.0, 9.0, 1.0);
const YAWN: SpringConfig = SpringConfig::new(40.0, 10.0, 1.0);
/// Each wobble of its edge, by how many bulges it has; lightly damped, so a knock rings.
const WOBBLES: [(f32, SpringConfig); 4] = [
    (2.0, SpringConfig::new(130.0, 3.2, 1.0)),
    (3.0, SpringConfig::new(160.0, 3.2, 1.0)),
    (4.0, SpringConfig::new(190.0, 3.2, 1.0)),
    (5.0, SpringConfig::new(220.0, 3.2, 1.0)),
];
const EPSILON: f32 = 0.002;
/// Springs whose motion is slower than this, per second, are only drifting: breathing, a sweep of
/// its eyes, a fading wobble. A landing or a glance moves far faster.
const DRIFTING: f32 = 0.5;
const CLOCK_ROUND: f32 = 1200.0;
const BREATH_ROUND: f32 = 100.0 * TAU;
/// A colour this near where it is fading to is only drifting.
const COLOR_DRIFTING: f32 = 0.03;
/// In body heights per second squared.
const GRAVITY: f32 = 9.0;
const BLINK: Duration = Duration::from_millis(160);
const CHEER: Duration = Duration::from_millis(1800);
const POKE: Duration = Duration::from_millis(800);
const BUBBLE_POP: Duration = Duration::from_millis(1800);
/// Between pressing down and leaving the ground.
const CROUCH: Duration = Duration::from_millis(70);
const ENCORE: Duration = Duration::from_millis(900);
const DOZE_AFTER: Duration = Duration::from_secs(45);
const YAWNING: Duration = Duration::from_millis(1600);
const GRUMPY: Duration = Duration::from_secs(2);
const POKES: usize = 4;
const PATIENCE: Duration = Duration::from_millis(2200);
const BLINK_BEFORE: f32 = 0.7;
/// Below this side Jelly uses bold simplified silhouettes without fine interior details.
const DETAIL_FROM: f32 = 38.0;
/// How much of its square's width the body takes at rest, and how much wider than tall it is.
const FILL: f32 = 0.78;
const WIDE: f32 = 1.4;
const MOST_SPREAD: f32 = 1.11;
const MOST_STRETCH: f32 = 1.14;
const MOST_WOBBLE: f32 = 1.055;
const NEAR_GROW: f32 = 1.03;

/// What active AI work Jelly acts out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Work {
    Thinking,
    Reading,
    Writing,
    Running,
    Searching,
    Delegating,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Activity {
    Rest,
    Busy(Work),
    /// Waiting on you.
    Asking,
    Asleep,
}

/// The acted-out visual scene drawn for a [`Pose`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Scene {
    Rest,
    Work(Work),
    Asking,
    Loading,
    Warning,
    Asleep,
    Cheering,
}

impl Scene {
    /// Camera fit scale, ground line fraction, and top prop clearance inside the square.
    fn framing(self) -> (f32, f32, f32) {
        match self {
            Self::Rest => (1.0, 0.79, 0.06),
            Self::Work(Work::Writing) => (0.92, 0.80, 0.16),
            Self::Work(Work::Reading) => (0.96, 0.80, 0.08),
            Self::Work(Work::Running) => (0.94, 0.81, 0.14),
            Self::Work(Work::Searching) => (0.92, 0.78, 0.08),
            Self::Work(Work::Thinking) => (0.88, 0.86, 0.34),
            Self::Work(Work::Delegating) => (0.78, 0.82, 0.12),
            Self::Asking => (0.86, 0.84, 0.24),
            Self::Loading => (0.82, 0.88, 0.34),
            Self::Warning => (0.94, 0.80, 0.08),
            Self::Asleep => (0.86, 0.80, 0.06),
            Self::Cheering => (0.82, 0.85, 0.26),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mood {
    pub activity: Activity,
    /// From 0 to 1, such as how much of a limit is gone; its eyelids grow heavy.
    pub tired: f32,
    pub color: u32,
    /// While it cheers.
    pub cheer_color: u32,
    /// The pointer is near, so it looks up at you.
    pub near: bool,
    /// Something it waits on is loading: it juggles glowing orbs.
    pub loading: bool,
    /// Something it depends on has gone wrong: it shivers nervously with a sweat drop.
    pub warning: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feeling {
    Happy,
    Asking,
    Tired,
    Asleep,
}

impl Feeling {
    const ALL: [Self; 4] = [Self::Happy, Self::Asking, Self::Tired, Self::Asleep];

    pub fn name(self) -> &'static str {
        match self {
            Self::Happy => "happy",
            Self::Asking => "asking",
            Self::Tired => "tired",
            Self::Asleep => "asleep",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|feeling| feeling.name() == name)
    }
}

/// One still of it, to draw.
#[derive(Clone, Debug, PartialEq)]
pub struct Pose {
    scene: Scene,
    color: [f32; 3],
    squash: f32,
    /// Off the ground, in body heights.
    lift: f32,
    grow: f32,
    fit: f32,
    ground_frac: f32,
    prop: f32,
    clock: f32,
    look: (f32, f32),
    open: f32,
    lid: f32,
    happy: f32,
    alert: f32,
    cheeks: f32,
    worry: f32,
    wobble: [(f32, f32, f32); 4],
    tilt: f32,
    face: (f32, f32),
    yawn: f32,
    puff: f32,
    grumpy: bool,
    near: bool,
    tired: f32,
    bubble_pop: Option<f32>,
}

#[derive(Clone, Copy, Debug)]
struct Blink {
    at: Instant,
    length: f32,
    depth: f32,
}

impl Blink {
    fn end(&self) -> Instant {
        self.at + Duration::from_secs_f32(self.length)
    }
}

fn before(until: Option<Instant>, now: Instant) -> bool {
    until.is_some_and(|until| now < until)
}

fn expire(until: &mut Option<Instant>, now: Instant) -> bool {
    let due = until.is_some_and(|until| now >= until);
    if due {
        *until = None;
    }
    due
}

/// Moves one character: give it a [`Mood`] as things change, step it each frame, and draw its
/// [`Body::pose`]. Calm, it animates while busy, asking, loading or warning and otherwise rests
/// between blinks, glances and idle habits, so it costs no frames while nothing happens; lively,
/// it breathes all the time.
pub struct Body {
    lively: bool,
    mood: Mood,
    scene: Scene,
    color: [f32; 3],
    /// The colour it is fading to.
    goal: [f32; 3],
    squash: Spring,
    grow: Spring,
    fit: Spring,
    ground_frac: Spring,
    prop: Spring,
    look_x: Spring,
    look_y: Spring,
    lid: Spring,
    happy: Spring,
    alert: Spring,
    cheeks: Spring,
    worry: Spring,
    /// Each wobble's bulges, size and phase.
    wobble: [(f32, Spring, f32); 4],
    tilt: Spring,
    face_y: Spring,
    yawn: Spring,
    puff: Spring,
    lift: f32,
    rise: f32,
    jump_at: Option<(Instant, f32)>,
    blink: Option<Blink>,
    next_too: Option<Blink>,
    next_blink: Instant,
    next_glance: Instant,
    glance_at: Option<(Instant, f32, f32)>,
    hold_look: Option<Instant>,
    look_back: Option<(f32, f32)>,
    next_beat: Instant,
    cheer_until: Option<Instant>,
    encore: u32,
    encore_side: f32,
    resting_since: Instant,
    next_habit: Instant,
    dozing: bool,
    yawn_until: Option<Instant>,
    pokes: Vec<Instant>,
    grumpy_until: Option<Instant>,
    bubble_popped_until: Option<Instant>,
    pointer: Option<(f32, f32)>,
    breath: f32,
    breath_phase: f32,
    /// Seconds active scenes have moved, for cycling props.
    clock: f32,
    seed: u32,
}

impl Body {
    /// Bodies with different `seed`s blink and look about at different times, so several shown
    /// at once do not move in step.
    pub fn new(lively: bool, mood: Mood, now: Instant, seed: u64) -> Self {
        let color = rgb(mood.color);
        let initial_scene = Self::resolve_scene(mood, false, false);
        let (fit, ground_frac, _) = initial_scene.framing();
        let initial_squash = if initial_scene == Scene::Asleep {
            0.80
        } else {
            1.0
        };
        let mut body = Self {
            lively,
            mood,
            scene: initial_scene,
            color,
            goal: color,
            squash: Spring::new(initial_squash, SQUASH, EPSILON),
            grow: Spring::new(1.0, SOFT, EPSILON),
            fit: Spring::new(fit, FRAME_FIT, EPSILON),
            ground_frac: Spring::new(ground_frac, FRAME_FIT, EPSILON),
            prop: Spring::new(1.0, PROP, EPSILON),
            look_x: Spring::new(0.0, LOOK, EPSILON),
            look_y: Spring::new(0.0, LOOK, EPSILON),
            lid: Spring::new(0.0, LID, EPSILON),
            happy: Spring::new(0.0, SOFT, EPSILON),
            alert: Spring::new(0.0, POP, EPSILON),
            cheeks: Spring::new(0.0, SOFT, EPSILON),
            worry: Spring::new(0.0, SOFT, EPSILON),
            wobble: WOBBLES
                .map(|(bulges, config)| (bulges, Spring::new(0.0, config, EPSILON), 0.0)),
            tilt: Spring::new(0.0, TILT, EPSILON),
            face_y: Spring::new(0.0, FACE, EPSILON),
            yawn: Spring::new(0.0, YAWN, EPSILON),
            puff: Spring::new(0.0, SOFT, EPSILON),
            lift: 0.0,
            rise: 0.0,
            jump_at: None,
            blink: None,
            next_too: None,
            next_blink: now + Duration::from_secs(2),
            next_glance: now + Duration::from_secs(1),
            glance_at: None,
            hold_look: None,
            look_back: None,
            next_beat: now,
            cheer_until: None,
            encore: 0,
            encore_side: 1.0,
            resting_since: now,
            next_habit: now,
            dozing: false,
            yawn_until: None,
            pokes: Vec::new(),
            grumpy_until: None,
            bubble_popped_until: None,
            pointer: None,
            breath: 1.0,
            breath_phase: 0.0,
            // Start mid-breath so even a settled calm asleep bubble is visible.
            clock: 1.0,
            // Xorshift never leaves zero, so no seed may give it.
            seed: (0x9e37_79b9 ^ (seed as u32).wrapping_mul(0x85eb_ca6b)).max(1),
        };
        body.next_blink = body.after(now, 1.5, 3.0);
        body.next_glance = body.after(now, 0.8, 1.6);
        body.next_habit = body.after(now, 8.0, 16.0);
        body.aim(now);
        body
    }

    fn resolve_scene(mood: Mood, cheering: bool, grumpy: bool) -> Scene {
        match mood.activity {
            Activity::Asking => Scene::Asking,
            Activity::Asleep => Scene::Asleep,
            _ if cheering && !grumpy => Scene::Cheering,
            Activity::Busy(work) => Scene::Work(work),
            Activity::Rest if mood.loading => Scene::Loading,
            Activity::Rest if mood.warning => Scene::Warning,
            Activity::Rest => Scene::Rest,
        }
    }

    fn current_scene(&self, now: Instant) -> Scene {
        Self::resolve_scene(self.mood, self.cheering(now), self.grumpy(now))
    }

    fn random(&mut self, low: f32, high: f32) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        low + (self.seed as f32 / u32::MAX as f32) * (high - low)
    }

    fn after(&mut self, now: Instant, low: f32, high: f32) -> Instant {
        now + Duration::from_secs_f32(self.random(low, high))
    }

    fn either(&mut self, amount: f32) -> f32 {
        if self.random(0.0, 1.0) < 0.5 {
            -amount
        } else {
            amount
        }
    }

    fn lean(&mut self, most: f32) {
        let lean = self.random(-most, most);
        self.tilt.kick(lean);
    }

    fn cheering(&self, now: Instant) -> bool {
        before(self.cheer_until, now)
    }

    fn asleep(&self) -> bool {
        self.mood.activity == Activity::Asleep
    }

    /// Lively, it moves all the time; calm, only while busy, asking, loading or warning.
    fn moving(&self) -> bool {
        self.lively
            || self.mood.loading
            || self.mood.warning
            || matches!(self.mood.activity, Activity::Busy(_) | Activity::Asking)
    }

    fn glancing(&self) -> bool {
        self.mood.activity == Activity::Rest
            && !self.mood.near
            && !self.mood.loading
            && !self.mood.warning
    }

    fn idle(&self) -> bool {
        self.glancing() && !self.dozing
    }

    fn grumpy(&self, now: Instant) -> bool {
        before(self.grumpy_until, now)
    }

    fn tracking(&self) -> bool {
        self.pointer.is_some() && self.mood.near && !self.asleep() && !self.dozing
    }

    fn look_at(&mut self, (x, y): (f32, f32)) {
        self.look_x.retarget(x, LOOK);
        self.look_y.retarget(y, LOOK);
    }

    fn follow(&mut self) {
        if let Some((x, y)) = self.pointer {
            self.look_at(((x * 0.8).tanh() * 0.9, (y * 0.8).tanh() * 0.6));
        }
    }

    /// Points each part where the mood and scene say.
    fn aim(&mut self, now: Instant) {
        let scene = self.current_scene(now);
        if scene != self.scene {
            self.scene = scene;
            self.prop.reset(0.08);
            self.prop.kick(2.0);
        }
        let (fit, ground_frac, _) = scene.framing();
        self.fit.retarget(fit, FRAME_FIT);
        self.ground_frac.retarget(ground_frac, FRAME_FIT);
        self.prop.retarget(1.0, PROP);

        let tired = self.mood.tired.clamp(0.0, 1.0);
        let asleep = scene == Scene::Asleep;
        let asking = scene == Scene::Asking;
        let grumpy = self.grumpy(now);
        let happy = if scene == Scene::Cheering { 1.0 } else { 0.0 };
        let focus_lid = match scene {
            Scene::Work(Work::Writing | Work::Reading) => 0.12,
            Scene::Work(Work::Thinking) => 0.14,
            _ => 0.0,
        };
        let (lid, pace) = if self.dozing {
            (0.82, DOZE)
        } else if asleep {
            (1.0, LID)
        } else if asking {
            (tired * 0.3, LID)
        } else {
            ((tired * 0.55).max(focus_lid), LID)
        };
        self.lid
            .retarget(if grumpy { lid.max(0.52) } else { lid }, pace);
        self.alert.retarget(if asking { 1.0 } else { 0.0 }, POP);
        self.happy.retarget(happy, SOFT);
        let near = if self.mood.near { 0.6 } else { 0.0 };
        let delegating = if scene == Scene::Work(Work::Delegating) {
            0.35
        } else {
            0.0
        };
        let puffed = if grumpy { 1.0 } else { 0.0 };
        self.cheeks
            .retarget(happy.max(near).max(delegating).max(puffed), SOFT);
        self.puff.retarget(puffed, SOFT);
        let worried = scene == Scene::Warning;
        self.worry.retarget(if worried { 1.0 } else { 0.0 }, SOFT);
        self.grow
            .retarget(if self.mood.near { NEAR_GROW } else { 1.0 }, SOFT);

        if before(self.hold_look, now) {
            return;
        }
        if self.tracking() {
            self.follow();
            return;
        }
        let look = if self.mood.near && !asleep && !self.dozing {
            Some((0.0, -0.25))
        } else if asleep || self.dozing {
            Some((0.0, 0.32))
        } else {
            match scene {
                Scene::Asking => Some((0.0, -0.16)),
                Scene::Rest | Scene::Cheering => None,
                // Active scenes drive look_x/look_y each step.
                _ => None,
            }
        };
        if let Some(look) = look {
            self.look_at(look);
        }
    }

    pub fn mood(&self) -> Mood {
        self.mood
    }

    pub fn set_lively(&mut self, lively: bool) {
        self.lively = lively;
    }

    pub fn set(&mut self, mood: Mood, now: Instant) {
        if mood == self.mood {
            return;
        }
        let was = self.mood;
        let was_scene = self.current_scene(now);
        let was_idle = self.idle();
        self.mood = mood;
        let now_scene = self.current_scene(now);
        if self.dozing && (mood.activity != was.activity || mood.near || mood.loading) {
            self.startle(now);
        }
        if now_scene != was_scene {
            self.jiggle(0.75);
            if was.activity == Activity::Asleep && !self.asleep() {
                self.startle(now);
                self.jump(1.0, now);
            } else if now_scene == Scene::Asking {
                self.jump(1.4, now);
            }
            self.next_beat = now + Duration::from_millis(600);
        }
        if mood.warning && !was.warning {
            self.flinch(now);
        }
        if self.idle() && !was_idle {
            self.resting_since = now;
            self.next_habit = self.after(now, 8.0, 16.0);
        }
        self.aim(now);
    }

    pub fn point(&mut self, at: Option<(f32, f32)>, now: Instant) {
        if at == self.pointer {
            return;
        }
        let was = self.tracking();
        self.pointer = at;
        if self.tracking() {
            self.follow();
        } else if was {
            self.aim(now);
        }
    }

    /// A hop of joy, such as when a task is done, and one more for each other done at once.
    pub fn cheer(&mut self, now: Instant, count: u32) {
        let more = count.saturating_sub(1);
        self.cheer_until = Some(now + CHEER + ENCORE * more);
        self.encore = more;
        self.encore_side = 1.0;
        self.jump(2.2, now);
        if more > 0 {
            self.tilt.kick(1.8);
        }
        self.aim(now);
    }

    /// Clicked: it wobbles and hops; while asleep, pops its sleep bubble.
    pub fn poke(&mut self, now: Instant) {
        self.pokes.retain(|at| now.duration_since(*at) < PATIENCE);
        self.pokes.push(now);
        if self.asleep() {
            self.bubble_popped_until = Some(now + BUBBLE_POP);
            self.jiggle(1.4);
            self.jump(1.3, now);
            self.aim(now);
            return;
        }
        if self.pokes.len() >= POKES {
            self.grumpy_until = Some(now + GRUMPY);
            self.cheer_until = None;
            self.jiggle(1.1);
            self.squash.kick(-2.2);
            self.lean(0.9);
            self.pokes.clear();
            self.aim(now);
            return;
        }
        if self.grumpy(now) {
            self.jiggle(0.7);
            self.aim(now);
            return;
        }
        if self.dozing {
            self.startle(now);
        }
        self.jiggle(1.3);
        self.cheer_until = Some(now + POKE);
        self.jump(1.9, now);
        self.lean(1.0);
        self.aim(now);
    }

    fn startle(&mut self, now: Instant) {
        self.dozing = false;
        self.resting_since = now;
        self.alert.kick(9.0);
        self.jiggle(1.3);
        self.squash.kick(2.5);
        self.lean(1.2);
        self.lid.reset(0.0);
    }

    fn flinch(&mut self, now: Instant) {
        self.squash.kick(-3.6);
        self.jiggle(1.1);
        self.start_blink(now, 0.22, 1.0);
        let way = self.either(1.4);
        let lean = self.random(0.5, 1.0) * way;
        self.tilt.kick(lean);
        self.face_y.kick(0.5);
    }

    fn start_blink(&mut self, now: Instant, length: f32, depth: f32) {
        self.blink = Some(Blink {
            at: now,
            length,
            depth,
        });
    }

    fn habit(&mut self, now: Instant) {
        let roll = self.random(0.0, 1.0);
        if self.mood.tired > 0.35 && roll < 0.55 {
            if self.yawn_until.is_none() {
                self.yawn.retarget(1.0, YAWN);
                self.yawn_until = Some(now + YAWNING);
            }
            return;
        }
        match self.random(0.0, 3.0) as u32 {
            0 => self.jump(0.8, now),
            1 => {
                self.jiggle(0.9);
                self.squash.kick(-1.8);
                let way = self.either(1.8);
                self.tilt.kick(way);
            }
            _ => {
                let x = self.random(-0.2, 0.2);
                self.look_at((x, 0.75));
                self.hold_look = Some(now + Duration::from_millis(1200));
                self.next_glance = now + Duration::from_millis(1400);
            }
        }
    }

    fn glance(&mut self, now: Instant) {
        let (from_x, from_y) = (self.look_x.target(), self.look_y.target());
        let away = from_x.hypot(from_y);
        let roll = self.random(0.0, 1.0);
        let (to, next) = if let Some(back) = self.look_back.take() {
            (back, self.after(now, 1.2, 3.2))
        } else if roll < 0.22 && away > 0.2 {
            ((0.0, 0.0), self.after(now, 1.5, 3.5))
        } else if roll < 0.34 && away > 0.3 {
            self.look_back = Some((from_x, from_y));
            ((0.0, 0.0), now + Duration::from_millis(280))
        } else if roll < 0.48 {
            let to = (self.random(-0.6, 0.6), self.random(-0.3, 0.2));
            (to, self.after(now, 4.5, 7.0))
        } else {
            let to = (self.random(-0.75, 0.75), self.random(-0.4, 0.3));
            (to, self.after(now, 1.2, 3.2))
        };
        if (to.0 - from_x).hypot(to.1 - from_y) > BLINK_BEFORE && self.blink.is_none() {
            self.start_blink(now, 0.14, 1.0);
            self.glance_at = Some((now + Duration::from_millis(60), to.0, to.1));
        } else {
            self.look_at(to);
        }
        self.next_glance = next;
    }

    fn jiggle(&mut self, amount: f32) {
        for index in 0..self.wobble.len() {
            let push = self.random(-1.0, 1.0) * amount / self.wobble[index].0.sqrt();
            self.wobble[index].1.kick(push);
        }
    }

    fn jump(&mut self, speed: f32, now: Instant) {
        if self.lift > 0.0 || self.jump_at.is_some() {
            return;
        }
        self.squash.kick(-2.2);
        self.jump_at = Some((now + CROUCH, speed));
    }

    /// Starts what its timers say is due: a blink, a glance, an asking hop, the end of a cheer.
    pub fn wake(&mut self, now: Instant) {
        if self.blink.is_some_and(|blink| now >= blink.end()) {
            self.blink = None;
        }
        if self.blink.is_none()
            && let Some(next) = self.next_too.filter(|next| now >= next.at)
        {
            self.next_too = None;
            self.start_blink(now, next.length, next.depth);
        }
        if now >= self.next_blink && !self.asleep() {
            let tired = self.mood.tired.clamp(0.0, 1.0);
            let length = BLINK.as_secs_f32() * (1.0 + tired * 1.5);
            let roll = self.random(0.0, 1.0);
            self.start_blink(now, length, if roll < 0.12 { 0.55 } else { 1.0 });
            if roll > 0.84 {
                self.next_too = Some(Blink {
                    at: now + Duration::from_secs_f32(length + 0.07),
                    length: length * 0.9,
                    depth: 1.0,
                });
            }
            self.next_blink = self.after(now, 1.6, 6.5);
        }
        if let Some((at, x, y)) = self.glance_at
            && now >= at
        {
            self.glance_at = None;
            self.look_at((x, y));
        }
        if expire(&mut self.hold_look, now) {
            self.aim(now);
        }
        if self.idle() && self.hold_look.is_none() && now >= self.next_glance {
            self.glance(now);
        }
        if expire(&mut self.cheer_until, now) {
            self.aim(now);
        }
        if expire(&mut self.grumpy_until, now) {
            self.aim(now);
        }
        if expire(&mut self.bubble_popped_until, now) {
            self.aim(now);
        }
        if expire(&mut self.yawn_until, now) {
            self.yawn.retarget(0.0, YAWN);
        }
        if self.idle() {
            if now >= self.resting_since + DOZE_AFTER {
                self.dozing = true;
                self.aim(now);
            } else if now >= self.next_habit {
                self.habit(now);
                self.next_habit = self.after(now, 9.0, 20.0);
            }
        }
        if self.mood.activity == Activity::Asking && now >= self.next_beat {
            let (pace, height) = if self.lively { (1.0, 1.0) } else { (1.4, 0.85) };
            self.jump(1.35 * height, now);
            self.next_beat = now + Duration::from_secs_f32(1.4 * pace);
        }
        if let Some((at, speed)) = self.jump_at
            && now >= at
        {
            self.jump_at = None;
            self.rise = speed;
            self.lift = f32::EPSILON;
            self.jiggle(0.4);
            self.lean(0.4);
        }
    }

    pub fn step(&mut self, dt: f32, now: Instant) {
        self.wake(now);
        let scene = self.current_scene(now);
        if self.moving() || scene == Scene::Cheering {
            self.clock = (self.clock + dt) % CLOCK_ROUND;
        }
        let t = self.clock;

        if self.lift > 0.0 {
            self.rise -= GRAVITY * dt;
            self.lift += self.rise * dt;
            if self.lift <= 0.0 {
                let impact = self.rise;
                if impact < -0.6 {
                    self.squash.kick(impact * 2.0);
                    self.jiggle(-impact * 0.45);
                    self.face_y.kick(-impact * 0.45);
                }
                self.lift = 0.0;
                self.rise = 0.0;
                if self.encore > 0 {
                    self.encore -= 1;
                    self.encore_side = -self.encore_side;
                    self.jump(1.85, now);
                    self.tilt.kick(1.4 * self.encore_side);
                }
            }
        }

        // Scene-driven posture, tilt and gaze (without arbitrary vertical bobbing).
        let (scene_sq, scene_tilt, scene_look) = match scene {
            Scene::Work(Work::Writing) => {
                let cycle = (t * 0.52).rem_euclid(1.0);
                let prog = if cycle < 0.82 {
                    cycle / 0.82
                } else {
                    1.0 - smooth(0.82, 0.98, cycle)
                };
                (
                    Some(0.965 + 0.012 * (t * 1.9).sin()),
                    -0.075 + (prog - 0.5) * 0.035,
                    Some((-0.35 + prog * 0.85, 0.42)),
                )
            }
            Scene::Work(Work::Reading) => {
                // Jelly faces us, so Jelly's left→right reading scans viewer-right (+x) → viewer-left (-x).
                let cycle = (t * 0.85).rem_euclid(3.0);
                let line_idx = cycle.floor();
                let line_prog = cycle.fract();
                let (lx, ly, tilt) = if cycle > 2.60 {
                    let frac = smooth(2.60, 2.98, cycle);
                    (
                        math::mix(-0.62, 0.62, frac),
                        0.24 - (frac * PI).sin() * 0.14,
                        math::mix(-0.04, 0.04, frac),
                    )
                } else {
                    let scan = if line_prog < 0.84 {
                        line_prog / 0.84
                    } else {
                        1.0 - smooth(0.84, 1.0, line_prog)
                    };
                    (
                        0.62 - scan * 1.24,
                        0.26 + line_idx * 0.10,
                        (0.5 - scan) * 0.04,
                    )
                };
                (Some(0.96 + 0.015 * (t * 1.8).sin()), tilt, Some((lx, ly)))
            }
            Scene::Work(Work::Running) => {
                let drum = t * 14.0;
                (
                    Some(0.97 + drum.cos().abs() * 0.025),
                    drum.sin() * 0.045,
                    Some(((t * 2.4).sin() * 0.42, 0.34)),
                )
            }
            Scene::Work(Work::Searching) => {
                let sweep = props::search_sweep(t);
                (
                    Some(0.98 + 0.02 * (t * 2.0).sin()),
                    sweep * 0.09,
                    Some((sweep * 0.68, (t * 2.6).cos() * 0.12 + 0.06)),
                )
            }
            Scene::Work(Work::Thinking) => (
                Some(1.01 + 0.022 * (t * 1.5).sin()),
                0.13 + (t * 1.0).sin() * 0.02,
                Some((
                    0.48 + (t * 0.7).sin() * 0.10,
                    -0.48 + (t * 0.8).cos() * 0.06,
                )),
            ),
            Scene::Work(Work::Delegating) => (
                Some(1.0 + 0.02 * (t * 2.4).sin()),
                (t * 1.9).sin() * 0.04,
                Some(((t * 1.9).sin() * 0.60, 0.10)),
            ),
            Scene::Asking => (Some(1.05), (t * 7.5).sin() * 0.045, Some((0.0, -0.16))),
            Scene::Loading => {
                let th = t * 2.8;
                (
                    Some(1.0 + 0.025 * (th * 2.0).sin()),
                    th.cos() * 0.05,
                    Some((th.cos() * 0.50, -0.48 + th.sin() * 0.18)),
                )
            }
            Scene::Warning => {
                if self.random(0.0, 1.0) < dt * 2.8 {
                    self.jiggle(0.32);
                }
                (
                    Some(0.94 + (t * 20.0).sin() * 0.015),
                    (t * 26.0).sin() * 0.038,
                    Some(((t * 3.0).sin() * 0.32, -0.08)),
                )
            }
            Scene::Asleep => (None, 0.0, None),
            Scene::Rest | Scene::Cheering => (None, 0.0, None),
        };

        if let Some(look) = scene_look
            && !self.tracking()
            && !self.mood.near
            && !before(self.hold_look, now)
        {
            self.look_at(look);
        }

        if self.lift > 0.0 {
            self.squash
                .retarget(1.0 + (self.rise.abs() * 0.045).min(0.13), SQUASH);
        } else if self.yawn.value() > 0.02 {
            self.squash.retarget(1.0 + 0.12 * self.yawn.value(), SQUASH);
        } else if let Some(sq) = scene_sq {
            self.squash.retarget(sq, SQUASH);
        } else if self.lively {
            let (base, depth, pace) = if self.asleep() {
                (0.80, 0.045, 1.5)
            } else {
                (1.0, 0.025, 2.1)
            };
            let wander = self.random(0.85, 1.15);
            self.breath += (wander - self.breath) * dt * 0.3;
            self.breath_phase = (self.breath_phase + dt * pace * self.breath) % BREATH_ROUND;
            let p = self.breath_phase;
            let breath = (p.sin() + 0.45 * (p * 0.41 + 1.3).sin()) / 1.3;
            self.squash.retarget(base + depth * breath, SQUASH);
        } else {
            self.squash
                .retarget(if self.asleep() { 0.80 } else { 1.0 }, SQUASH);
        }

        self.face_y
            .retarget((self.rise * 0.03).clamp(-0.06, 0.06), FACE);
        self.tilt
            .retarget(scene_tilt - 0.05 * self.yawn.value(), TILT);

        self.goal = rgb(if scene == Scene::Cheering {
            self.mood.cheer_color
        } else {
            self.mood.color
        });
        let ease = 1.0 - (-dt * 6.0).exp();
        for (channel, goal) in self.color.iter_mut().zip(self.goal) {
            *channel += (goal - *channel) * ease;
            if (goal - *channel).abs() < 0.002 {
                *channel = goal;
            }
        }
        for spring in self.springs_mut() {
            spring.advance(dt, now);
        }
        for (bulges, size, phase) in &mut self.wobble {
            size.advance(dt, now);
            *phase = (*phase + dt * (1.2 + *bulges * 0.4)) % TAU;
        }
    }

    fn springs(&self) -> [&Spring; 16] {
        [
            &self.squash,
            &self.grow,
            &self.fit,
            &self.ground_frac,
            &self.prop,
            &self.look_x,
            &self.look_y,
            &self.lid,
            &self.happy,
            &self.alert,
            &self.cheeks,
            &self.worry,
            &self.tilt,
            &self.face_y,
            &self.yawn,
            &self.puff,
        ]
    }

    fn springs_mut(&mut self) -> [&mut Spring; 16] {
        [
            &mut self.squash,
            &mut self.grow,
            &mut self.fit,
            &mut self.ground_frac,
            &mut self.prop,
            &mut self.look_x,
            &mut self.look_y,
            &mut self.lid,
            &mut self.happy,
            &mut self.alert,
            &mut self.cheeks,
            &mut self.worry,
            &mut self.tilt,
            &mut self.face_y,
            &mut self.yawn,
            &mut self.puff,
        ]
    }

    pub fn is_settled(&self) -> bool {
        !self.moving()
            && self.lift == 0.0
            && self.jump_at.is_none()
            && self.blink.is_none()
            && self.bubble_popped_until.is_none()
            && self.color == rgb(self.mood.color)
            && self.springs().iter().all(|spring| spring.is_settled())
            && self.wobble.iter().all(|(_, size, _)| size.is_settled())
    }

    /// Moving, but only drifting, with no hop or blink under way.
    pub fn is_drifting(&self) -> bool {
        self.lift == 0.0
            && self.jump_at.is_none()
            && self.blink.is_none()
            && self.bubble_popped_until.is_none()
            && self
                .color
                .iter()
                .zip(self.goal)
                .all(|(channel, goal)| (goal - channel).abs() < COLOR_DRIFTING)
            && self
                .springs()
                .into_iter()
                .chain(self.wobble.iter().map(|(_, size, _)| size))
                .all(|spring| spring.motion() < DRIFTING)
    }

    /// Acting out a working session, which can last hours, so it is drawn at the drifting pace.
    pub fn is_working(&self) -> bool {
        matches!(self.mood.activity, Activity::Busy(_)) && !self.mood.near
    }

    /// When it next has something to do while calm and still.
    pub fn due(&self) -> Option<Instant> {
        let glance = self.idle().then(|| {
            self.hold_look
                .map_or(self.next_glance, |held| held.max(self.next_glance))
        });
        let idle = self
            .idle()
            .then(|| self.next_habit.min(self.resting_since + DOZE_AFTER));
        let second = self
            .next_too
            .map(|next| self.blink.map_or(next.at, |blink| next.at.max(blink.end())));
        [
            (!self.asleep()).then_some(self.next_blink),
            glance,
            idle,
            second,
            self.cheer_until,
            self.grumpy_until,
            self.bubble_popped_until,
            self.yawn_until,
            self.hold_look,
            self.glance_at.map(|(at, _, _)| at),
            self.jump_at.map(|(at, _)| at),
        ]
        .into_iter()
        .flatten()
        .min()
    }

    pub fn pose(&self, now: Instant) -> Pose {
        let blink = self.blink.map_or(0.0, |blink| {
            let progress = now.saturating_duration_since(blink.at).as_secs_f32() / blink.length;
            if progress <= 1.0 {
                (1.0 - (progress * 2.0 - 1.0).abs()) * blink.depth
            } else {
                0.0
            }
        });
        let alert = self.alert.value();
        let mut wobble = [(0.0, 0.0, 0.0); 4];
        for (out, (bulges, size, phase)) in wobble.iter_mut().zip(&self.wobble) {
            *out = (*bulges, size.value(), *phase);
        }
        let bubble_pop = self.bubble_popped_until.and_then(|until| {
            (now < until).then(|| {
                1.0 - until.saturating_duration_since(now).as_secs_f32() / BUBBLE_POP.as_secs_f32()
            })
        });
        Pose {
            scene: self.current_scene(now),
            color: self.color,
            squash: self.squash.value(),
            lift: self.lift,
            grow: self.grow.value(),
            fit: self.fit.value(),
            ground_frac: self.ground_frac.value(),
            prop: self.prop.value().clamp(0.0, 1.12),
            clock: self.clock,
            look: (self.look_x.value(), self.look_y.value()),
            open: (1.0 - blink) * (1.0 + 0.18 * alert),
            lid: self.lid.value().clamp(0.0, 1.0),
            happy: self.happy.value(),
            alert,
            cheeks: self.cheeks.value(),
            worry: self.worry.value(),
            wobble,
            tilt: self.tilt.value() + self.look_x.value() * 0.05,
            face: (self.look_x.value() * 0.05, self.face_y.value()),
            yawn: self.yawn.value().max(0.0),
            puff: self.puff.value().max(0.0),
            grumpy: self.grumpy(now),
            near: self.mood.near,
            tired: self.mood.tired.clamp(0.0, 1.0),
            bubble_pop,
        }
    }
}

fn black(a: f32) -> Color {
    [0.0, 0.0, 0.0, a]
}

/// An eye as one outline that bends from open toward a shut arc and toward a happy arc, so it never
/// swaps shape from one frame to the next.
struct Eye {
    ew: f32,
    eh: f32,
    /// From 0 to 1, how far it bends toward the shut arc, which sags by `sag`.
    shut: f32,
    sag: f32,
    /// From 0 to 1, how far it bends toward the happy arc, over being shut.
    joy: f32,
    /// Half the arcs' thickness.
    half: f32,
}

impl Eye {
    /// Round `(x, y)`, open `open` high under a lid at `lid`.
    fn outline(&self, x: f32, y: f32, open: f32, lid: f32) -> Vec<(f32, f32)> {
        const STEPS: usize = 12;
        let Self {
            ew,
            eh,
            shut,
            sag,
            joy,
            half,
        } = *self;
        let width = math::mix(math::mix(ew, ew * 0.9, shut), ew, joy);
        let at = |u: f32, top: bool| {
            let round = (1.0 - u * u).max(0.0).sqrt();
            // A quadratic curve whose control is midway, as `curve` draws it.
            let bend = (1.0 - u * u) / 2.0;
            let (open_y, thick) = if top {
                ((y - open * round).max(lid).min(y + open * round), -half)
            } else {
                (y + open * round, half)
            };
            let shut_y = y + eh * (0.2 + (sag - 0.2) * bend) + thick;
            let happy_y = y + eh * (0.2 - bend) + thick;
            (
                x + u * width,
                math::mix(math::mix(open_y, shut_y, shut), happy_y, joy),
            )
        };
        let along = |i: usize| -(i as f32 / STEPS as f32 * PI).cos();
        (0..=STEPS)
            .map(|i| at(along(i), true))
            .chain((0..=STEPS).rev().map(|i| at(along(i), false)))
            .collect()
    }
}

/// A squircle of half-width `a` and half-height `b` round `(cx, cy)`, its edge pushed out by the
/// wobbles.
fn squircle(pose: &Pose, cx: f32, cy: f32, a: f32, b: f32) -> Vec<(f32, f32)> {
    (0..72)
        .map(|i| {
            let th = i as f32 / 72.0 * TAU;
            let push = 1.0
                + pose
                    .wobble
                    .iter()
                    .map(|(bulges, size, phase)| size * 0.09 * (bulges * th + phase).sin())
                    .sum::<f32>()
                    .clamp(-(MOST_WOBBLE - 1.0), MOST_WOBBLE - 1.0);
            let (c, s) = (th.cos(), th.sin());
            (
                cx + a * push * c.signum() * c.abs().sqrt(),
                cy + b * push * s.signum() * s.abs().sqrt(),
            )
        })
        .collect()
}

fn paint(pose: &Pose, x0: f32, y0: f32, side: f32, shapes: &mut Vec<Shape>) {
    let small = side < DETAIL_FROM;
    let detail = !small;
    let pad = (side * 0.03).max(0.9);
    let (_, _, top_pad) = pose.scene.framing();
    let small_fit_adj = if small
        && matches!(
            pose.scene,
            Scene::Work(Work::Delegating | Work::Thinking)
                | Scene::Loading
                | Scene::Asking
                | Scene::Cheering
        ) {
        0.94
    } else {
        1.0
    };
    let fit = (pose.fit * small_fit_adj).clamp(0.70, 1.0);
    let w = side * FILL * fit;
    let h = w / WIDE;
    let ground = y0
        + (side * pose.ground_frac).clamp(side * 0.62, side - pad - (side * 0.055).max(1.5));

    let sy = pose.squash.min(MOST_STRETCH);
    let asleep_melt = if pose.scene == Scene::Asleep {
        1.11
    } else {
        1.0
    };
    let sx = (1.0 + (1.0 - sy) * 0.85).min(MOST_SPREAD) * (1.0 + 0.05 * pose.puff) * asleep_melt;
    let g = pose.grow;

    // Reserve clearance above the body for tall props so a hop never clips the square.
    let top_need = h * sy * g * MOST_WOBBLE + side * top_pad;
    let hop = if small { 0.16 } else { 0.30 };
    let room = (ground - (y0 + pad) - top_need).max(0.0);
    let lift = (pose.lift * side * hop).min(room);
    let (base_x, base_y) = (x0 + side / 2.0, ground - lift);
    let (sin, cos) = pose.tilt.sin_cos();
    let (face_x, face_y) = (pose.face.0 * w, pose.face.1 * h);
    let (mx, my, mw) = (pose.look.0 * w * 0.04, -h * 0.30, w * 0.06);

    let frame = Frame {
        x0,
        y0,
        side,
        pad,
        small,
        detail,
        w,
        h,
        ground,
        base_x,
        base_y,
        sx,
        sy,
        g,
        sin,
        cos,
        face_x,
        face_y,
        color: pose.color,
        prop: pose.prop,
        clock: pose.clock,
        mouth: (mx, my),
        bubble_pop: pose.bubble_pop,
    };
    let ink = color(rgb(CRUST), 1.0);

    props::paint_back(pose.scene, &frame, shapes);

    let off = (lift / (side * 0.18)).clamp(0.0, 1.0);
    let shadow = ellipse(
        base_x,
        (ground + 1.0).min(y0 + side - pad),
        w * 0.42 * sx * (1.0 - off * 0.3),
        (side * 0.028).max(1.0),
    );
    fill(shapes, &shadow, black(0.32 * (1.0 - off * 0.6)));

    fill(
        shapes,
        &frame.place(squircle(pose, 0.0, -h / 2.0, w / 2.0, h / 2.0)),
        color(pose.color, 0.93),
    );
    // Darker inner core swirls gently while juggling orbs in Loading.
    let (core_x, core_y) = if pose.scene == Scene::Loading {
        (
            (pose.clock * 4.2).cos() * w * 0.055,
            (pose.clock * 4.2).sin() * h * 0.045,
        )
    } else {
        (0.0, 0.0)
    };
    let core = mix(pose.color, rgb(CRUST), 0.13);
    fill(
        shapes,
        &frame.place(squircle(
            pose,
            core_x,
            -h * 0.42 + core_y,
            w * 0.3,
            h * 0.28,
        )),
        color(core, 0.6),
    );
    fill(
        shapes,
        &frame.place(ellipse(-w * 0.2, -h * 0.8, w * 0.13, h * 0.07)),
        white(0.22),
    );
    fill(
        shapes,
        &frame.place(ellipse(-w * 0.3, -h * 0.68, w * 0.025, w * 0.025)),
        white(0.36),
    );

    if pose.cheeks > 0.02 {
        let blush = color(rgb(PINK), pose.cheeks * 0.55);
        let big = 1.0 + 0.45 * pose.puff;
        for side in [-1.0, 1.0] {
            fill(
                shapes,
                &frame.face(ellipse(
                    side * w * 0.3,
                    -h * 0.36,
                    w * 0.07 * big,
                    w * 0.042 * big,
                )),
                blush,
            );
        }
    }

    let lens = props::lens_local(pose.scene, small, w, h, pose.clock);
    let cy = -h * 0.52;
    let dx = w * 0.18;
    let ew = w * if small { 0.088 } else { 0.075 };
    let eh = h * if small { 0.19 } else { 0.17 };
    let joy = pose.happy.clamp(0.0, 1.0);
    let shut = smooth(0.35, 0.1, pose.open)
        .max(smooth(0.75, 0.95, pose.lid))
        .max(smooth(0.1, 0.6, pose.yawn));
    let sag = 0.2 + 0.35 * smooth(0.9, 1.0, pose.lid);
    let half = (ew * 0.32).max(if small { 0.65 / g } else { 0.5 / g });

    for eye_side in [-1.0, 1.0] {
        let x = eye_side * dx + pose.look.0 * w * 0.08;
        let y = cy + pose.look.1 * h * 0.08;
        let mag = lens.map_or(1.0, |(lx, ly)| {
            let dist = (x - lx).hypot(y - ly);
            let boost = if small { 0.72 } else { 0.52 };
            1.0 + boost * smooth(w * 0.24, w * 0.04, dist) * pose.prop
        });
        let eye = Eye {
            ew: ew * mag,
            eh: eh * mag,
            shut,
            sag,
            joy,
            half,
        };
        let open = eh * pose.open * mag;
        let lid = y - open + open * 2.0 * pose.lid;
        fill(shapes, &frame.face(eye.outline(x, y, open, lid)), ink);
        let glint = 0.85 * (1.0 - shut) * (1.0 - joy);
        if detail && glint > 0.02 {
            // Cut off by its lid, as its eye is.
            let spot = ellipse(
                x - ew * mag * 0.32,
                y - open * 0.4,
                ew * mag * 0.32,
                ew * mag * 0.32,
            )
            .into_iter()
            .map(|(gx, gy)| (gx, gy.max(lid)))
            .collect();
            fill(shapes, &frame.face(spot), white(glint));
        }
        if pose.scene == Scene::Warning {
            let by = y - eh * if small { 1.25 } else { 1.18 };
            stroke(
                shapes,
                &frame.face(vec![
                    (x - eye_side * ew * 0.95, by - eh * 0.22),
                    (x + eye_side * ew * 0.95, by + eh * 0.16),
                ]),
                if small {
                    1.25
                } else {
                    (side * 0.028).max(1.2)
                },
                ink,
            );
        }
    }

    // Mouth expressions.
    if joy > 0.05 {
        let (sw, dip) = (mw * joy, mw * 1.3 * joy);
        stroke(
            shapes,
            &frame.face(curve((mx - sw, my), (mx, my + dip), (mx + sw, my))),
            (mw * 0.28 * g * joy).max(1.0),
            ink,
        );
    }
    let frown = pose.worry.clamp(0.0, 1.0) * (1.0 - joy);
    if frown > 0.05 {
        let (sw, base) = (mw * 0.95, my + mw * 0.4);
        stroke(
            shapes,
            &frame.face(curve(
                (mx - sw, base),
                (mx, base - mw * 1.2 * frown),
                (mx + sw, base),
            )),
            (mw * 0.28 * g).max(1.0),
            ink,
        );
    }
    let gasp = pose.alert * (1.0 - joy) * (1.0 - pose.yawn);
    if gasp > 0.02 {
        fill(
            shapes,
            &frame.face(ellipse(
                mx,
                my + mw * 0.2,
                mw * 0.38 * gasp,
                mw * 0.48 * gasp,
            )),
            ink,
        );
    }
    if pose.yawn > 0.03 {
        fill(
            shapes,
            &frame.face(ellipse(
                mx,
                my + mw * 0.35,
                mw * 0.5 * pose.yawn,
                mw * 0.85 * pose.yawn,
            )),
            ink,
        );
    }
    if pose.grumpy && pose.puff > 0.05 {
        let (sw, y) = (mw * 0.6, my + mw * 0.3);
        stroke(
            shapes,
            &frame.face(vec![(mx - sw, y), (mx + sw, y)]),
            (mw * 0.26 * g).max(1.0),
            color(rgb(CRUST), pose.puff.min(1.0)),
        );
    }
    let rest = (1.0 - joy)
        * (1.0 - (frown * 2.0).clamp(0.0, 1.0))
        * (1.0 - (gasp * 3.0).clamp(0.0, 1.0))
        * (1.0 - (pose.yawn * 3.0).clamp(0.0, 1.0))
        * (1.0 - pose.puff.min(1.0));
    if detail && rest > 0.05 && pose.scene != Scene::Asleep {
        if pose.scene == Scene::Work(Work::Thinking) {
            stroke(
                shapes,
                &frame.face(curve(
                    (mx - mw * 0.3, my + mw * 0.2),
                    (mx + mw * 0.15, my + mw * 0.05),
                    (mx + mw * 0.55, my + mw * 0.25),
                )),
                (mw * 0.24 * g).max(1.0),
                color(rgb(CRUST), rest),
            );
        } else {
            let smile = if pose.near { 0.85 } else { 0.4 } - pose.tired * 0.7;
            let (sw, y) = (mw * 0.6, my + mw * 0.1);
            stroke(
                shapes,
                &frame.face(curve(
                    (mx - sw, y),
                    (mx, y + mw * 0.75 * smile),
                    (mx + sw, y),
                )),
                (mw * 0.22 * g).max(1.0),
                color(rgb(CRUST), rest),
            );
        }
    }

    props::paint_front(pose.scene, &frame, shapes);
}

pub fn mark(pose: Pose) -> Mark {
    Mark::Drawn(Rc::new(move |side| drawing(&pose, side)))
}

impl Pose {
    pub fn feeling(feeling: Option<Feeling>) -> Self {
        let scene = match feeling {
            None | Some(Feeling::Tired) => Scene::Rest,
            Some(Feeling::Happy) => Scene::Cheering,
            Some(Feeling::Asking) => Scene::Asking,
            Some(Feeling::Asleep) => Scene::Asleep,
        };
        let (fit, ground_frac, _) = scene.framing();
        let rest = Self {
            scene,
            color: rgb(LAVENDER),
            squash: 1.0,
            lift: 0.0,
            grow: 1.0,
            fit,
            ground_frac,
            prop: 1.0,
            clock: 0.35,
            look: (0.0, 0.0),
            open: 1.0,
            lid: 0.0,
            happy: 0.0,
            alert: 0.0,
            cheeks: 0.0,
            worry: 0.0,
            wobble: WOBBLES.map(|(bulges, _)| (bulges, 0.0, 0.0)),
            tilt: 0.0,
            face: (0.0, 0.0),
            yawn: 0.0,
            puff: 0.0,
            grumpy: false,
            near: false,
            tired: 0.0,
            bubble_pop: None,
        };
        match feeling {
            None => rest,
            Some(Feeling::Happy) => Self {
                color: rgb(GREEN),
                happy: 1.0,
                cheeks: 1.0,
                clock: 0.35,
                ..rest
            },
            Some(Feeling::Asking) => Self {
                color: rgb(YELLOW),
                squash: 1.05,
                open: 1.18,
                alert: 1.0,
                look: (0.0, -0.16),
                clock: 0.16,
                ..rest
            },
            Some(Feeling::Tired) => Self {
                color: mix(rgb(LAVENDER), rgb(OVERLAY2), 0.55),
                lid: 0.55,
                look: (0.0, 0.3),
                tired: 1.0,
                ..rest
            },
            Some(Feeling::Asleep) => Self {
                color: rgb(OVERLAY1),
                squash: 0.80,
                lid: 1.0,
                look: (0.0, 0.32),
                clock: 1.0,
                ..rest
            },
        }
    }
}

/// `pose` in a square of `side`.
pub fn drawing(pose: &Pose, side: f32) -> Drawing {
    let mut shapes = Vec::new();
    paint(pose, 0.0, 0.0, side, &mut shapes);
    Drawing { side, shapes }
}

#[cfg(test)]
#[path = "body_test.rs"]
mod tests;
