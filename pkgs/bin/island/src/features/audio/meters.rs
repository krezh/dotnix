//! Level meters, as pavucontrol draws them: peak-detecting record streams, for which the server
//! sends only the highest sample of each slice. They run only while the panel shows them.

use std::{collections::HashMap, ops::ControlFlow, sync::Mutex};

use libpulse_binding::{
    context::Context,
    def::BufferAttr,
    sample::{Format, Spec},
    stream::{FlagSet as StreamFlags, Stream},
};
use tracing::debug;

use super::state::{AudioState, Target};
use crate::{pulse, sync};

/// What a level meter listens to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Probe {
    Output,
    Input,
    App(u32),
}

/// Both 0 to 1 on a decibel scale.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Peak {
    pub level: f32,
    /// The recent highest level, falling slowly.
    pub hold: f32,
}

/// Shared between the worker, which measures, and the panel, which reads.
#[derive(Default)]
pub struct Levels {
    peaks: HashMap<Probe, Peak>,
    /// How many islands have the panel open; meters run only while at least one does.
    watchers: usize,
}

impl Levels {
    pub fn watch(&mut self) -> bool {
        self.watchers += 1;
        self.watchers == 1
    }

    pub fn unwatch(&mut self) -> bool {
        self.watchers = self.watchers.saturating_sub(1);
        self.watchers == 0
    }

    pub fn read(&self) -> HashMap<Probe, Peak> {
        self.peaks.clone()
    }

    fn watched(&self) -> bool {
        self.watchers > 0
    }
}

/// Peaks arrive this many times a second.
const RATE: u32 = 30;
/// The quietest a meter shows, below full scale.
const FLOOR_DB: f32 = 60.0;
/// How far a level falls per peak once the sound drops.
const FALL: f32 = 0.05;
const HOLD_FALL: f32 = 0.01;

pub fn loudness(peak: f32) -> f32 {
    if peak <= 0.0 || !peak.is_finite() {
        return 0.0;
    }
    ((20.0 * peak.log10() + FLOOR_DB) / FLOOR_DB).clamp(0.0, 1.0)
}

/// A source to listen to and, for an app, its stream on the sink it is played to.
type Want = (Probe, String, Option<u32>);

fn wanted(state: &AudioState) -> Vec<Want> {
    let mut wanted = Vec::new();
    if let Some(sink) = state.default_device(Target::Output) {
        wanted.push((Probe::Output, sink.monitor.clone(), None));
    }
    if let Some(source) = state.default_device(Target::Input) {
        wanted.push((Probe::Input, source.name.clone(), None));
    }
    for app in &state.playing {
        if let Some(sink) = state.sink(app.device) {
            wanted.push((Probe::App(app.index), sink.monitor.clone(), Some(app.index)));
        }
    }
    wanted
}

fn open(context: &mut Context, source: &str, app: Option<u32>) -> Option<Stream> {
    let spec = Spec {
        format: Format::F32le,
        channels: 1,
        rate: RATE,
    };
    let mut stream = Stream::new(context, "peak", &spec, None)?;
    if let Some(index) = app {
        stream.set_monitor_stream(index).ok()?;
    }
    let attr = BufferAttr {
        maxlength: u32::MAX,
        tlength: u32::MAX,
        prebuf: u32::MAX,
        minreq: u32::MAX,
        fragsize: size_of::<f32>() as u32,
    };
    let flags = StreamFlags::PEAK_DETECT | StreamFlags::ADJUST_LATENCY | StreamFlags::DONT_MOVE;
    stream
        .connect_record(Some(source), Some(&attr), flags)
        .ok()?;
    Some(stream)
}

/// The loudest peak that arrived since last time, if any did.
fn loudest(stream: &mut Stream) -> Option<f32> {
    let mut loudest: Option<f32> = None;
    let _ = pulse::drain(stream, |sample| {
        let peak = sample.abs();
        loudest = Some(loudest.map_or(peak, |loudest| loudest.max(peak)));
        ControlFlow::Continue(())
    });
    loudest
}

#[derive(Default)]
pub struct Meters {
    open: Vec<(Want, Stream)>,
}

impl Meters {
    /// Opens what the panel shows and closes the rest, or closes all once it stops reading.
    /// Whether any meter moved.
    pub fn update(
        &mut self,
        context: &mut Context,
        state: &AudioState,
        levels: &Mutex<Levels>,
    ) -> bool {
        if levels.lock().is_ok_and(|levels| levels.watched()) {
            self.sync(context, wanted(state));
        } else if !self.open.is_empty() {
            debug!("level meters stopped");
            self.open.clear();
        }
        self.measure(&mut sync::lock(levels))
    }

    fn sync(&mut self, context: &mut Context, wanted: Vec<Want>) {
        self.open.retain(|(want, _)| wanted.contains(want));
        for want in wanted {
            if self.open.iter().any(|(open, _)| *open == want) {
                continue;
            }
            match open(context, &want.1, want.2) {
                Some(stream) => self.open.push((want, stream)),
                None => debug!(probe = ?want.0, source = want.1, "cannot start a level meter"),
            }
        }
    }

    /// Whether any peak changed.
    fn measure(&mut self, levels: &mut Levels) -> bool {
        let before = levels.peaks.len();
        levels
            .peaks
            .retain(|probe, _| self.open.iter().any(|((open, _, _), _)| open == probe));
        let mut moved = levels.peaks.len() != before;
        for ((probe, _, _), stream) in &mut self.open {
            let Some(peak) = loudest(stream) else {
                continue;
            };
            let entry = levels.peaks.entry(*probe).or_default();
            let was = *entry;
            entry.level = loudness(peak).max(entry.level - FALL);
            entry.hold = entry.level.max(entry.hold - HOLD_FALL);
            moved |= *entry != was;
        }
        moved
    }
}

#[cfg(test)]
#[path = "meters_test.rs"]
mod tests;
