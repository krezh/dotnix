use std::{cell::Cell, time::Instant};

use super::{Feature, Feed, IslandInfo, Local, Surface};
use crate::{
    bar_widget::notches,
    components::badge::{PULSE, pulsed},
    compositor,
    rim::{Length, Rim, Tone},
    spring::Spring,
    stage::{SHAPE_SPRING, glide},
    supervisor,
    wm::Monitor,
};

const EPSILON: f32 = 0.002;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Active,
    Occupied,
    Empty,
    Urgent,
}

struct Mark {
    id: String,
    state: State,
    presence: Spring,
}

/// Each workspace on this island's monitor, as lengths of the rim, and the light over the active
/// one, counted in lengths from the first.
pub struct Track {
    marks: Vec<Mark>,
    from: Spring,
    to: Spring,
    shown: Spring,
    since: Instant,
}

impl Default for Track {
    fn default() -> Self {
        Self {
            marks: Vec::new(),
            from: Spring::new(0.0, SHAPE_SPRING, EPSILON),
            to: Spring::new(1.0, SHAPE_SPRING, EPSILON),
            shown: Spring::new(0.0, SHAPE_SPRING, EPSILON),
            since: Instant::now(),
        }
    }
}

impl Track {
    fn update(&mut self, monitor: Option<&Monitor>, animate: bool) {
        let workspaces = monitor.map_or(&[][..], |monitor| &monitor.workspaces[..]);
        let active = monitor.and_then(|monitor| monitor.active.as_deref());

        let order: Vec<String> = self.marks.iter().map(|mark| mark.id.clone()).collect();
        let mut old = std::mem::take(&mut self.marks);
        let mut next: Vec<Mark> = Vec::with_capacity(workspaces.len() + old.len());
        for workspace in workspaces {
            let state = if Some(workspace.id.as_str()) == active {
                State::Active
            } else if workspace.urgent {
                State::Urgent
            } else if workspace.occupied {
                State::Occupied
            } else {
                State::Empty
            };
            let mark = match old.iter().position(|mark| mark.id == workspace.id) {
                Some(index) => {
                    let mut mark = old.remove(index);
                    mark.state = state;
                    mark.presence.retarget(1.0, SHAPE_SPRING);
                    mark
                }
                None => {
                    let mut presence = Spring::new(0.0, SHAPE_SPRING, EPSILON);
                    presence.retarget(1.0, SHAPE_SPRING);
                    Mark {
                        id: workspace.id.clone(),
                        state,
                        presence,
                    }
                }
            };
            next.push(mark);
        }

        for mut gone in old {
            gone.presence.retarget(0.0, SHAPE_SPRING);
            let at = order
                .iter()
                .position(|id| id == &gone.id)
                .and_then(|index| {
                    order[..index]
                        .iter()
                        .rev()
                        .find_map(|before| next.iter().position(|mark| mark.id == *before))
                })
                .map_or(0, |index| index + 1);
            next.insert(at, gone);
        }
        self.marks = next;

        if let Some(index) = self
            .marks
            .iter()
            .position(|mark| mark.state == State::Active)
        {
            let start: f32 = self.marks[..index]
                .iter()
                .map(|mark| mark.presence.target())
                .sum();
            let end = start + 1.0;
            self.from.retarget(start, glide(start < self.from.target()));
            self.to.retarget(end, glide(end > self.to.target()));
        }
        let staying = self
            .marks
            .iter()
            .filter(|mark| mark.presence.target() > 0.0)
            .count();
        self.shown
            .retarget(if staying > 1 { 1.0 } else { 0.0 }, SHAPE_SPRING);

        if !animate {
            for spring in self.springs() {
                spring.reset(spring.target());
            }
        }
    }

    fn springs(&mut self) -> impl Iterator<Item = &mut Spring> {
        self.marks.iter_mut().map(|mark| &mut mark.presence).chain([
            &mut self.from,
            &mut self.to,
            &mut self.shown,
        ])
    }

    fn moving(&self) -> bool {
        !self
            .marks
            .iter()
            .map(|mark| &mark.presence)
            .chain([&self.from, &self.to, &self.shown])
            .all(Spring::is_settled)
    }

    /// An urgent workspace's light is pulsing.
    fn alarming(&self) -> bool {
        self.shown.target() > 0.0
            && self
                .marks
                .iter()
                .any(|mark| mark.state == State::Urgent && mark.presence.target() > 0.0)
    }

    fn rim(&self) -> Option<Rim> {
        if self.marks.is_empty() {
            return None;
        }
        let through = self.since.elapsed().as_secs_f32() / PULSE.as_secs_f32();
        Some(Rim {
            shown: self.shown.value().clamp(0.0, 1.0),
            lengths: self
                .marks
                .iter()
                .map(|mark| Length {
                    tone: match mark.state {
                        State::Empty => Tone::Faint,
                        State::Urgent => Tone::Alarm,
                        State::Active | State::Occupied => Tone::Bright,
                    },
                    share: mark.presence.value().clamp(0.0, 1.0),
                })
                .collect(),
            light: (self.from.value(), self.to.value()),
            pulse: pulsed(through.fract()),
        })
    }
}

impl Local for Track {
    fn advance(&mut self, dt: f32, now: Instant) {
        for spring in self.springs() {
            spring.advance(dt, now);
        }
        self.marks
            .retain(|mark| !(mark.presence.target() == 0.0 && mark.presence.is_settled()));
    }

    fn is_settled(&self) -> bool {
        !self.moving() && !self.alarming()
    }

    fn is_drifting(&self) -> bool {
        !self.moving() && self.alarming()
    }
}

pub struct Workspaces {
    /// Scrolled over the bar so far, short of a whole notch.
    scrolled: Cell<f32>,
}

impl Feature for Workspaces {
    const NAME: &'static str = "workspaces";

    type State = ();

    type Event = ();

    fn start(_: Feed<()>) -> Self {
        Self {
            scrolled: Cell::new(0.0),
        }
    }
}

impl Surface for Workspaces {
    type Local = Track;

    fn sync_local(_: &(), track: &mut Track, island: &IslandInfo<'_>, animate: bool) {
        track.update(island.monitor, animate);
    }

    fn rim(_: &(), track: &Track) -> Option<Rim> {
        track.rim()
    }

    fn rim_scrolled(&self, delta: f32) {
        let steps = notches(&self.scrolled, delta);
        if steps != 0
            && let Some(backend) = compositor::backend()
        {
            supervisor::spawn("island-workspace-focus", move || {
                backend.focus_relative(-steps)
            });
        }
    }
}

#[cfg(test)]
#[path = "workspaces_test.rs"]
mod tests;
