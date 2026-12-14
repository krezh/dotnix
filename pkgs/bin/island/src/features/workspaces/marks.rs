//! The lengths along one of the island's rims, each coming in and going out on its own, and the
//! light over the current one.

use crate::{
    spring::Spring,
    stage::{SHAPE_SPRING, glide},
};

pub(super) const EPSILON: f32 = 0.002;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum State {
    Active,
    Occupied,
    Empty,
    Urgent,
}

pub(super) struct Mark {
    pub(super) id: String,
    pub(super) state: State,
    /// Its own color, kept as it goes.
    pub(super) hue: Option<u32>,
    pub(super) presence: Spring,
}

/// One length per thing a rim tracks, and the light over the active one, counted in lengths from
/// the first.
pub(super) struct Marks {
    pub(super) marks: Vec<Mark>,
    pub(super) from: Spring,
    pub(super) to: Spring,
}

impl Default for Marks {
    fn default() -> Self {
        Self {
            marks: Vec::new(),
            from: Spring::new(0.0, SHAPE_SPRING, EPSILON),
            to: Spring::new(1.0, SHAPE_SPRING, EPSILON),
        }
    }
}

impl Marks {
    /// Takes `next` in its order: those already there stay, new ones grow in, and those gone
    /// shrink away where they were.
    pub(super) fn arrange(&mut self, next: Vec<(String, State, Option<u32>)>) {
        let order: Vec<String> = self.marks.iter().map(|mark| mark.id.clone()).collect();
        let mut old = std::mem::take(&mut self.marks);
        let mut marks: Vec<Mark> = Vec::with_capacity(next.len() + old.len());
        for (id, state, hue) in next {
            let mark = match old.iter().position(|mark| mark.id == id) {
                Some(index) => {
                    let mut mark = old.remove(index);
                    mark.state = state;
                    mark.hue = hue.or(mark.hue);
                    mark.presence.retarget(1.0, SHAPE_SPRING);
                    mark
                }
                None => {
                    let mut presence = Spring::new(0.0, SHAPE_SPRING, EPSILON);
                    presence.retarget(1.0, SHAPE_SPRING);
                    Mark {
                        id,
                        state,
                        hue,
                        presence,
                    }
                }
            };
            marks.push(mark);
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
                        .find_map(|before| marks.iter().position(|mark| mark.id == *before))
                })
                .map_or(0, |index| index + 1);
            marks.insert(at, gone);
        }
        self.marks = marks;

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
    }

    /// Those not going.
    pub(super) fn staying(&self) -> usize {
        self.marks
            .iter()
            .filter(|mark| mark.presence.target() > 0.0)
            .count()
    }

    pub(super) fn urgent(&self) -> bool {
        self.marks
            .iter()
            .any(|mark| mark.state == State::Urgent && mark.presence.target() > 0.0)
    }

    pub(super) fn springs(&mut self) -> impl Iterator<Item = &mut Spring> {
        self.marks
            .iter_mut()
            .map(|mark| &mut mark.presence)
            .chain([&mut self.from, &mut self.to])
    }

    pub(super) fn settled(&self) -> bool {
        self.marks
            .iter()
            .map(|mark| &mark.presence)
            .chain([&self.from, &self.to])
            .all(Spring::is_settled)
    }

    /// Lets go of those gone once they have shrunk away.
    pub(super) fn sweep(&mut self) {
        self.marks
            .retain(|mark| !(mark.presence.target() == 0.0 && mark.presence.is_settled()));
    }

    pub(super) fn light(&self) -> (f32, f32) {
        (self.from.value(), self.to.value())
    }
}
