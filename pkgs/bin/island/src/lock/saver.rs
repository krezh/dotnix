//! The screensaver as the lock found it, played on from where it is, and then on in the glass.

use std::time::Instant;

use crate::gpu::{Drift, WavesLook};
use crate::screensaver::{Face, Placed, Playing, Sea, Settings, span};
use crate::time::monotonic_at;

/// How soft the waves are in the glass, in pixels on a screen 1080 tall, and how strong.
const SOFT: f32 = 80.0;
const STRONG: f32 = 0.365;

#[derive(Clone)]
pub struct Saver {
    playing: Playing,
    sea: Sea,
    settings: Settings,
    /// The part of the scene a screen shows, in logical pixels.
    scene: [f32; 4],
}

impl Saver {
    /// `None` if none is playing, or only just, as it is still coming in.
    pub fn find(settings: &Settings) -> Option<Self> {
        let playing = crate::screensaver::playing()?;
        (settings.come(playing.elapsed()) >= 1.0).then(|| Self::of(playing, settings))
    }

    /// The waves alone, where none is playing.
    pub fn fresh(settings: &Settings) -> Self {
        Self::of(Playing::new(), settings)
    }

    fn of(playing: Playing, settings: &Settings) -> Self {
        Self {
            sea: Sea::new(playing.seed),
            playing,
            settings: settings.clone(),
            scene: [0.0, 0.0, 1.0, 1.0],
        }
    }

    /// As one screen among `all` shows it.
    pub fn on(&self, own: Placed, all: &[Placed]) -> Self {
        let others = all.iter().copied().filter(|_| self.settings.span_outputs);
        Self {
            scene: span(others, own, 1.0),
            ..self.clone()
        }
    }

    pub fn face(&self, size: (f32, f32)) -> Option<Face> {
        let settings = &self.settings;
        settings
            .clock
            .then(|| Face::at(size, self.playing.elapsed(), settings.clock_drift))
    }

    /// Where it has the time and the date on a screen so many pixels big, in pixels.
    pub fn written(&self, (width, height): (u32, u32), scale: f32) -> [[f32; 4]; 2] {
        let size = (width as f32 / scale, height as f32 / scale);
        self.face(size).map_or([[0.0; 4]; 2], |face| {
            face.written().map(|sides| sides.map(|side| side * scale))
        })
    }

    /// The waves, `melted` into the glass so far, for a screen with `scale` pixels for each
    /// logical one, as they are at `now`.
    pub fn look(&self, scale: f32, melted: f32, now: Instant) -> WavesLook {
        let elapsed = self.settings.gone(self.playing.elapsed_at(now));
        let mut look = self.sea.at(elapsed, self.scene.map(|side| side * scale));
        look.soft = melted * SOFT * look.scene[3] / 1080.0;
        look.shown = 1.0 - melted;
        look.drift = Drift::at(monotonic_at(now), melted);
        look
    }

    /// The waves as they go on in the glass, which flows `by` as much as it ever does.
    pub fn in_glass(&self, scale: f32, by: f32, now: Instant) -> WavesLook {
        let mut look = self.look(scale, 1.0, now);
        look.shown = STRONG * by;
        look.drift.by = by;
        look
    }
}
