//! How awww brings a new wallpaper in, worked out from the time alone rather than frame by frame.

use std::time::Duration;

use serde::Deserialize;

use crate::{
    gpu::{Coming, Reveal},
    limits::{above, at_least, within},
    math::bezier,
};

/// awww's own curve.
const CURVE: [f32; 4] = [0.54, 0.0, 0.34, 0.99];

/// awww's names for them.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    None,
    Simple,
    Fade,
    Left,
    Right,
    Top,
    Bottom,
    Wipe,
    Wave,
    Grow,
    Center,
    Outer,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Position {
    Center,
    Top,
    Bottom,
    Left,
    Right,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl Position {
    /// As shares of the screen from its top left.
    fn place(self) -> [f32; 2] {
        match self {
            Self::Center => [0.5, 0.5],
            Self::Top => [0.5, 0.0],
            Self::Bottom => [0.5, 1.0],
            Self::Left => [0.0, 0.5],
            Self::Right => [1.0, 0.5],
            Self::TopLeft => [0.0, 0.0],
            Self::TopRight => [1.0, 0.0],
            Self::BottomLeft => [0.0, 1.0],
            Self::BottomRight => [1.0, 1.0],
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Transition {
    pub kind: Kind,
    /// Where `grow` starts and `outer` ends.
    pub position: Position,
    /// Which way `wipe` and `wave` go, in degrees: 0 right to left, 90 top to bottom.
    #[serde(deserialize_with = "within::<0, 360, _, _>")]
    pub angle: f32,
    #[serde(deserialize_with = "at_least::<0, _, _>")]
    pub seconds: f32,
    #[serde(deserialize_with = "above::<0, _, _>")]
    pub fps: f32,
    /// How much nearer its new colour a pixel comes each frame, of 255.
    #[serde(deserialize_with = "within::<1, 255, _, _>")]
    pub step: f32,
}

impl Default for Transition {
    fn default() -> Self {
        Self {
            kind: Kind::Grow,
            position: Position::Center,
            angle: 45.0,
            seconds: 3.0,
            fps: 60.0,
            step: 120.0,
        }
    }
}

impl Transition {
    /// How long a pixel takes to turn once the front has reached it.
    fn trail(&self) -> f32 {
        (255.0 / self.step.max(1.0)).ceil() / self.fps.max(1.0)
    }

    fn coming(&self) -> Coming {
        // awww counts its angles from the right, up being positive.
        let toward = |degrees: f32| {
            let (sin, cos) = degrees.to_radians().sin_cos();
            [-cos, sin]
        };
        match self.kind {
            Kind::None => Coming::Whole,
            Kind::Simple | Kind::Fade => Coming::Fade,
            Kind::Right => Coming::Along(toward(0.0)),
            Kind::Top => Coming::Along(toward(90.0)),
            Kind::Left => Coming::Along(toward(180.0)),
            Kind::Bottom => Coming::Along(toward(270.0)),
            Kind::Wipe => Coming::Along(toward(self.angle)),
            Kind::Wave => Coming::Wave(toward(self.angle)),
            Kind::Grow => Coming::Grow(self.position.place()),
            Kind::Center => Coming::Grow([0.5, 0.5]),
            Kind::Outer => Coming::Outer(self.position.place()),
        }
    }

    /// How much of the new wallpaper shows `since` it started coming; all of it once it is done.
    pub fn reveal(&self, since: Duration) -> Reveal {
        let since = since.as_secs_f32();
        let trail = self.trail();
        let run = match self.kind {
            Kind::None => 0.0,
            Kind::Simple => trail,
            _ => self.seconds.max(0.01),
        };
        if since >= run + trail || run == 0.0 {
            return Reveal::WHOLE;
        }
        if self.kind == Kind::Simple {
            let front = (since / run).min(1.0);
            return Reveal {
                coming: Coming::Fade,
                front,
                back: front,
            };
        }
        Reveal {
            coming: self.coming(),
            front: bezier(CURVE, since / run),
            back: bezier(CURVE, (since - trail) / run),
        }
    }
}

#[cfg(test)]
#[path = "transition_test.rs"]
mod tests;
