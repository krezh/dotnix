//! This island's part of the workspaces: each workspace on its monitor as lengths of the bottom
//! rim, and the special workspaces along the top.

use std::{collections::BTreeMap, time::Instant};

use super::{
    marks::{EPSILON, Marks, State},
    specials::Specials,
};
use crate::{
    components::badge::{PULSE, pulsed},
    features::Local,
    rim::{Edge, Length, Rim, Tone},
    spring::Spring,
    stage::SHAPE_SPRING,
    theme::BLUE,
    wm::Monitor,
};

/// How strongly regular workspaces stay visible while a special workspace overlay is open.
const SPECIAL_OPEN_FOCUS: f32 = 0.48;

pub struct Track {
    workspaces: Marks,
    shown: Spring,
    specials: Specials,
    since: Instant,
}

impl Default for Track {
    fn default() -> Self {
        Self {
            workspaces: Marks::default(),
            shown: Spring::new(0.0, SHAPE_SPRING, EPSILON),
            specials: Specials::default(),
            since: Instant::now(),
        }
    }
}

impl Track {
    pub(super) fn update(
        &mut self,
        monitor: Option<&Monitor>,
        colors: &BTreeMap<String, u32>,
        animate: bool,
    ) {
        let workspaces = monitor.map_or(&[][..], |monitor| &monitor.workspaces[..]);
        let active = monitor.and_then(|monitor| monitor.active.as_deref());
        self.workspaces.arrange(
            workspaces
                .iter()
                .map(|workspace| {
                    let state = if Some(workspace.id.as_str()) == active {
                        State::Active
                    } else if workspace.urgent {
                        State::Urgent
                    } else if workspace.occupied {
                        State::Occupied
                    } else {
                        State::Empty
                    };
                    (workspace.id.clone(), state, None)
                })
                .collect(),
        );
        let shown = if self.workspaces.staying() > 1 {
            1.0
        } else {
            0.0
        };
        self.shown.retarget(shown, SHAPE_SPRING);
        if !animate {
            for spring in self.workspaces.springs().chain([&mut self.shown]) {
                spring.reset(spring.target());
            }
        }
        let specials = monitor.map_or(&[][..], |monitor| &monitor.specials[..]);
        self.specials.update(specials, colors, animate);
    }

    fn moving(&self) -> bool {
        !(self.workspaces.settled() && self.shown.is_settled() && self.specials.settled())
    }

    /// An urgent workspace's light is pulsing.
    fn alarming(&self) -> bool {
        (self.shown.target() > 0.0 && self.workspaces.urgent()) || self.specials.alarming()
    }

    fn pulse(&self) -> f32 {
        let through = self.since.elapsed().as_secs_f32() / PULSE.as_secs_f32();
        pulsed(through.fract())
    }

    pub(super) fn rim(&self) -> Option<Rim> {
        if self.workspaces.marks.is_empty() {
            return None;
        }
        Some(Rim {
            edge: Edge::Bottom,
            shown: self.shown.value().clamp(0.0, 1.0),
            lengths: self
                .workspaces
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
            light: self.workspaces.light(),
            light_color: BLUE,
            lit: 1.0,
            focus: 1.0 - (1.0 - SPECIAL_OPEN_FOCUS) * self.specials.lit_value(),
            pulse: self.pulse(),
        })
    }

    pub(super) fn top_rim(&self) -> Option<Rim> {
        self.specials.rim(self.pulse())
    }

    pub(super) fn special_open(&self) -> bool {
        self.specials.is_open()
    }

    pub(super) fn special_label(&self) -> Option<(&str, u32)> {
        self.specials.label()
    }
}

impl Local for Track {
    fn advance(&mut self, dt: f32, now: Instant) {
        for spring in self
            .workspaces
            .springs()
            .chain([&mut self.shown])
            .chain(self.specials.springs())
        {
            spring.advance(dt, now);
        }
        self.workspaces.sweep();
        self.specials.sweep();
    }

    fn is_settled(&self) -> bool {
        !self.moving() && !self.alarming()
    }

    fn is_drifting(&self) -> bool {
        !self.moving() && self.alarming()
    }
}

#[cfg(test)]
#[path = "track_test.rs"]
mod tests;
