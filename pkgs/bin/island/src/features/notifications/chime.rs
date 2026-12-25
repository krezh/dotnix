//! The sounds a new notification can make, each worked out from its notes.

use std::f64::consts::{PI, TAU};

use serde::Deserialize;

pub(super) const RATE: u32 = 48_000;
/// How loud the loudest tenth of a second is at full volume, so every sound is as loud as the rest.
const LOUDNESS: f64 = 0.125_892_541;
const ATTACK: f64 = 0.009;
const FADE: f64 = 0.06;
/// How fast a bent note reaches its pitch.
const BEND: f64 = 0.02;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Sound {
    #[default]
    Rise,
    Glass,
    Wood,
    Drop,
    Settle,
    Off,
}

struct Partial {
    /// Times the note's pitch.
    ratio: f64,
    level: f64,
    /// Seconds.
    decay: f64,
}

const fn partial(ratio: f64, level: f64, decay: f64) -> Partial {
    Partial {
        ratio,
        level,
        decay,
    }
}

const SOFT: &[Partial] = &[
    partial(1.0, 1.0, 0.16),
    partial(2.0, 0.072, 0.08),
    partial(3.0, 0.02, 0.04),
];
const BELL: &[Partial] = &[
    partial(1.0, 1.0, 0.22),
    partial(2.0, 0.088, 0.14),
    partial(3.01, 0.032, 0.07),
    partial(4.2, 0.012, 0.04),
];
const WOOD: &[Partial] = &[
    partial(1.0, 1.0, 0.11),
    partial(3.93, 0.064, 0.03),
    partial(9.2, 0.012, 0.01),
];

struct Note {
    /// Seconds in.
    at: f64,
    pitch: f64,
    level: f64,
    /// How far off its pitch it starts, as a part of it.
    bend: f64,
}

const fn note(at: f64, pitch: f64, level: f64) -> Note {
    Note {
        at,
        pitch,
        level,
        bend: 0.0,
    }
}

struct Recipe {
    seconds: f64,
    timbre: &'static [Partial],
    notes: &'static [Note],
}

impl Sound {
    pub(super) const ALL: [Sound; 6] = [
        Sound::Rise,
        Sound::Glass,
        Sound::Wood,
        Sound::Drop,
        Sound::Settle,
        Sound::Off,
    ];

    pub(super) fn name(self) -> &'static str {
        match self {
            Sound::Rise => "rise",
            Sound::Glass => "glass",
            Sound::Wood => "wood",
            Sound::Drop => "drop",
            Sound::Settle => "settle",
            Sound::Off => "off",
        }
    }

    pub(super) fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|sound| sound.name() == name)
    }

    fn recipe(self) -> Option<Recipe> {
        let (seconds, timbre, notes): (_, _, &[Note]) = match self {
            Sound::Rise => (
                0.75,
                SOFT,
                const { &[note(0.0, 439.507, 0.8), note(0.095, 658.513, 1.0)] },
            ),
            Sound::Glass => (
                0.95,
                BELL,
                const { &[note(0.0, 522.66, 0.75), note(0.11, 783.107, 0.9)] },
            ),
            Sound::Wood => (
                0.55,
                WOOD,
                const { &[note(0.0, 391.553, 0.9), note(0.085, 586.667, 1.0)] },
            ),
            Sound::Drop => (
                0.45,
                SOFT,
                &[Note {
                    at: 0.0,
                    pitch: 586.667,
                    level: 1.0,
                    bend: -0.18,
                }],
            ),
            Sound::Settle => (
                0.8,
                SOFT,
                const { &[note(0.0, 658.513, 0.8), note(0.1, 522.66, 1.0)] },
            ),
            Sound::Off => return None,
        };
        Some(Recipe {
            seconds,
            timbre,
            notes,
        })
    }

    /// Mono, at [`RATE`]; `None` when off.
    pub(super) fn samples(self) -> Option<Vec<f32>> {
        let recipe = self.recipe()?;
        let rate = f64::from(RATE);
        let mut samples = vec![0.0; (recipe.seconds * rate).round() as usize];
        for note in recipe.notes {
            let start = (note.at * rate).round() as usize;
            for partial in recipe.timbre {
                let mut phase = 0.0_f64;
                for (index, sample) in samples[start..].iter_mut().enumerate() {
                    let time = index as f64 / rate;
                    let rise = eased(time / ATTACK);
                    let fall = (-time / partial.decay).exp();
                    *sample += note.level * partial.level * rise * fall * phase.sin();
                    let bent = 1.0 + note.bend * (-time / BEND).exp();
                    phase += TAU * note.pitch * partial.ratio * bent / rate;
                }
            }
        }
        for (index, sample) in samples.iter_mut().rev().enumerate() {
            *sample *= eased(index as f64 / rate / FADE);
        }
        let gain = LOUDNESS / loudest(&samples);
        Some(
            samples
                .into_iter()
                .map(|sample| (sample * gain) as f32)
                .collect(),
        )
    }
}

fn eased(part: f64) -> f64 {
    0.5 - 0.5 * (PI * part.min(1.0)).cos()
}

/// The level of the loudest tenth of a second.
fn loudest(samples: &[f64]) -> f64 {
    let window = RATE as usize / 10;
    let (mut sum, mut most) = (0.0_f64, 0.0_f64);
    for (index, sample) in samples.iter().enumerate() {
        sum += sample * sample;
        if let Some(gone) = index.checked_sub(window) {
            sum -= samples[gone] * samples[gone];
        }
        most = most.max(sum);
    }
    (most / window as f64).sqrt()
}

#[cfg(test)]
#[path = "chime_test.rs"]
mod tests;
