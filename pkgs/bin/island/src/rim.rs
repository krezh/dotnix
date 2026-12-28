//! A rim of the island as data, along its bottom or top edge: one length along it for each thing a
//! feature tracks, and a light over the one that is current. The frontend draws it.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Faint,
    Bright,
    Alarm,
    /// Its own color, as faint as [`Tone::Bright`] is bright.
    Hue(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Bottom,
    Top,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Length {
    pub tone: Tone,
    /// How much of a whole length it takes, below 1 while it comes or goes.
    pub share: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Rim {
    pub edge: Edge,
    /// From 0, hidden, to 1; it fades and draws in toward its middle as it hides.
    pub shown: f32,
    pub lengths: Vec<Length>,
    /// The lit stretch, from its start to its end, counted in lengths from the first.
    pub light: (f32, f32),
    pub light_color: u32,
    /// How strongly the light shows, from 0 to 1, as it comes and goes.
    pub lit: f32,
    /// How strongly non-alarm marks show, from 0 to 1; softened when the other edge has focus.
    pub focus: f32,
    /// How strongly [`Tone::Alarm`] shows now, up to 1, as it pulses.
    pub pulse: f32,
}
