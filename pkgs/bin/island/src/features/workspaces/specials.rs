//! The special workspaces along the island's top edge, each in its own color, and the one open
//! over this monitor: its light and its name.

use std::collections::BTreeMap;

use super::marks::{EPSILON, Marks, State};
use crate::{
    palette,
    rim::{Edge, Length, Rim, Tone},
    spring::Spring,
    stage::SHAPE_SPRING,
    wm::Special,
};

pub(super) struct Specials {
    marks: Marks,
    shown: Spring,
    lit: Spring,
    /// The open one's name and color, kept while the island lets go of it.
    open: Option<(String, u32)>,
    is_open: bool,
}

impl Default for Specials {
    fn default() -> Self {
        Self {
            marks: Marks::default(),
            shown: Spring::new(0.0, SHAPE_SPRING, EPSILON),
            lit: Spring::new(0.0, SHAPE_SPRING, EPSILON),
            open: None,
            is_open: false,
        }
    }
}

/// The color set for `name` in the settings, or the one its name always takes.
pub(super) fn color_of(name: &str, colors: &BTreeMap<String, u32>) -> u32 {
    colors
        .get(name)
        .copied()
        .unwrap_or_else(|| palette::hashed(name))
}

impl Specials {
    pub(super) fn update(
        &mut self,
        specials: &[Special],
        colors: &BTreeMap<String, u32>,
        animate: bool,
    ) {
        let was_lit = self.lit.target() > 0.0;
        self.marks.arrange(
            specials
                .iter()
                .map(|special| {
                    let state = if special.open {
                        State::Active
                    } else if special.urgent {
                        State::Urgent
                    } else {
                        State::Occupied
                    };
                    let hue = color_of(&special.name, colors);
                    (special.name.clone(), state, Some(hue))
                })
                .collect(),
        );
        let open = specials.iter().find(|special| special.open);
        self.is_open = open.is_some();
        if let Some(open) = open {
            self.open = Some((open.label().to_owned(), color_of(&open.name, colors)));
        }
        if self.is_open && !was_lit {
            for spring in [&mut self.marks.from, &mut self.marks.to] {
                spring.reset(spring.target());
            }
        }
        let on = if self.is_open { 1.0 } else { 0.0 };
        self.lit.retarget(on, SHAPE_SPRING);
        let shown = if self.marks.staying() > 0 { 1.0 } else { 0.0 };
        self.shown.retarget(shown, SHAPE_SPRING);
        if !animate {
            for spring in self.springs() {
                spring.reset(spring.target());
            }
        }
    }

    pub(super) fn springs(&mut self) -> impl Iterator<Item = &mut Spring> {
        self.marks.springs().chain([&mut self.shown, &mut self.lit])
    }

    pub(super) fn settled(&self) -> bool {
        self.marks.settled() && [&self.shown, &self.lit].into_iter().all(Spring::is_settled)
    }

    pub(super) fn sweep(&mut self) {
        self.marks.sweep();
    }

    /// A hidden one with an urgent window is pulsing.
    pub(super) fn alarming(&self) -> bool {
        self.shown.target() > 0.0 && self.marks.urgent()
    }

    pub(super) fn rim(&self, pulse: f32) -> Option<Rim> {
        if self.marks.marks.is_empty() {
            return None;
        }
        Some(Rim {
            edge: Edge::Top,
            shown: self.shown.value().clamp(0.0, 1.0),
            lengths: self
                .marks
                .marks
                .iter()
                .map(|mark| Length {
                    tone: match (mark.state, mark.hue) {
                        (State::Urgent, _) => Tone::Alarm,
                        (_, Some(hue)) => Tone::Hue(hue),
                        (_, None) => Tone::Bright,
                    },
                    share: mark.presence.value().clamp(0.0, 1.0),
                })
                .collect(),
            light: self.marks.light(),
            light_color: self.open.as_ref().map_or(0, |(_, color)| *color),
            lit: self.lit.value().clamp(0.0, 1.0),
            focus: 1.0,
            pulse,
        })
    }

    pub(super) fn lit_value(&self) -> f32 {
        self.lit.value().clamp(0.0, 1.0)
    }

    pub(super) fn is_open(&self) -> bool {
        self.is_open
    }

    /// The open one's name and color, still there while its name folds away.
    pub(super) fn label(&self) -> Option<(&str, u32)> {
        self.open
            .as_ref()
            .map(|(label, color)| (label.as_str(), *color))
    }
}
