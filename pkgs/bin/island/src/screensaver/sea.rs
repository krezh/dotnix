//! How the waves move: the same seed at the same moment is the same sea, whichever process draws it.

use std::{f64::consts::TAU, time::Duration};

use crate::gpu::{Drift, Layer, WavesLook};

/// The scene height the waves are laid out for.
const HEIGHT: f32 = 1080.0;
/// How far the light reaches below a crest there.
const DOWN: f32 = 35.0;
/// Turns of the colors a second.
const COLORS_GO: f64 = 0.018;

struct Rest {
    /// Where it lies and how far it drifts from there, as shares of the scene's height.
    y: f32,
    drift: f32,
    drift_speed: f64,
    drift_from: f64,
    heights: [f32; 3],
    reach: f32,
    hue: f64,
    strength: f32,
}

const REST: [Rest; 3] = [
    Rest {
        y: 0.35,
        drift: 0.24,
        drift_speed: 0.08,
        drift_from: 0.0,
        heights: [160.0, 80.0, 35.0],
        reach: 220.0,
        hue: 0.0,
        strength: 0.85,
    },
    Rest {
        y: 0.50,
        drift: 0.28,
        drift_speed: 0.06,
        drift_from: 2.1,
        heights: [210.0, 110.0, 50.0],
        reach: 260.0,
        hue: 2.4,
        strength: 0.90,
    },
    Rest {
        y: 0.65,
        drift: 0.22,
        drift_speed: 0.07,
        drift_from: 4.2,
        heights: [170.0, 90.0, 40.0],
        reach: 200.0,
        hue: 4.8,
        strength: 0.80,
    },
];
/// What a layer's three waves turn by over a pixel and a second, at least and at most.
const TURNS: [(f64, f64); 3] = [(0.0010, 0.0018), (0.0022, 0.0038), (0.005, 0.009)];
const SPEEDS: [(f64, f64); 3] = [(0.16, 0.28), (0.20, 0.35), (0.30, 0.50)];
/// The second wave runs against the others.
const WAYS: [f64; 3] = [1.0, -1.0, 1.0];
const FROM: [f64; 3] = [0.0, 1.4 + TAU / 4.0, 3.1];

#[derive(Clone, Debug, PartialEq)]
pub struct Sea {
    turns: [[f64; 3]; 3],
    speeds: [[f64; 3]; 3],
}

/// SplitMix64, as a share of one.
fn next(state: &mut u64) -> f64 {
    *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut mixed = *state;
    mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    ((mixed ^ (mixed >> 31)) >> 11) as f64 / (1_u64 << 53) as f64
}

impl Sea {
    pub fn new(seed: u64) -> Self {
        let mut state = seed;
        let mut pick = |ranges: [(f64, f64); 3]| {
            ranges.map(|(least, most)| least + (most - least) * next(&mut state))
        };
        let mut sea = Self {
            turns: [[0.0; 3]; 3],
            speeds: [[0.0; 3]; 3],
        };
        for layer in 0..REST.len() {
            sea.turns[layer] = pick(TURNS);
            sea.speeds[layer] = pick(SPEEDS);
        }
        sea
    }

    /// The sea after `elapsed` as a screen sees it whose part of the scene is `scene`: its left
    /// and top there, then the scene's size, in pixels.
    pub fn at(&self, elapsed: Duration, scene: [f32; 4]) -> WavesLook {
        let time = elapsed.as_secs_f64();
        let height = scene[3];
        let scale = height / HEIGHT;
        let layers = std::array::from_fn(|index| {
            let rest = &REST[index];
            let drift = (time * rest.drift_speed + rest.drift_from).sin() as f32 * rest.drift;
            Layer {
                y: (rest.y + drift) * height,
                reach: rest.reach * scale,
                hue: (time * COLORS_GO + rest.hue).rem_euclid(1.0) as f32,
                strength: rest.strength,
                turns: self.turns[index].map(|turn| turn as f32 / scale),
                along: std::array::from_fn(|wave| {
                    let gone = time * self.speeds[index][wave] * WAYS[wave];
                    (gone + FROM[wave]).rem_euclid(TAU) as f32
                }),
                heights: rest.heights.map(|height| height * scale),
            }
        });
        WavesLook {
            scene,
            layers,
            down: DOWN * scale,
            soft: 0.0,
            shown: 1.0,
            drift: Drift::default(),
        }
    }
}

#[cfg(test)]
#[path = "sea_test.rs"]
mod tests;
