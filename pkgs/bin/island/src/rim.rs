//! The island's bottom rim as data: one length along it for each thing a feature tracks, and a
//! light over the one that is current. The frontend draws it.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Faint,
    Bright,
    Alarm,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Length {
    pub tone: Tone,
    /// How much of a whole length it takes, below 1 while it comes or goes.
    pub share: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Rim {
    /// From 0, hidden, to 1; it fades and draws in toward its middle as it hides.
    pub shown: f32,
    pub lengths: Vec<Length>,
    /// The lit stretch, from its start to its end, counted in lengths from the first.
    pub light: (f32, f32),
    /// How strongly [`Tone::Alarm`] shows now, up to 1, as it pulses.
    pub pulse: f32,
}
