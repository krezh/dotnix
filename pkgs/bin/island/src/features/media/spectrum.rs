//! A spectrum of whatever is playing, captured from the default output's monitor through the
//! PulseAudio protocol (served by pipewire-pulse) and analysed in-process: no external tools.

use std::{
    cell::Cell,
    f32::consts::PI,
    ops::ControlFlow,
    rc::Rc,
    sync::{Arc, Mutex},
};

use libpulse_binding::{
    context::{State, subscribe::InterestMaskSet},
    def::BufferAttr,
    mainloop::standard::{IterateResult, Mainloop},
    sample::{Format, Spec},
    stream::{FlagSet as StreamFlags, State as StreamState, Stream},
};

use tracing::{debug, error};

use crate::{
    features::Feed,
    pulse, supervisor,
    sync::{Watchers, Watching, lock},
};

/// The bar widget's bands.
pub const BARS: usize = 10;
/// The panel's bands, across its seek bar.
pub const PANEL_BARS: usize = 48;
const RATE: u32 = 48_000;
/// Samples per analysis window; 2048 at 48 kHz resolves ~23 Hz, enough to separate the low bands.
const WINDOW: usize = 2048;
/// New samples between analyses: 30 spectra per second.
const HOP: usize = RATE as usize / 30;
const LOW_HZ: f32 = 50.0;
const HIGH_HZ: f32 = 12_000.0;
/// Spectra per second, which cava's smoothing constants are corrected for.
const FRAMERATE: f64 = RATE as f64 / HOP as f64;
/// cava's default smoothing strength (0.77): higher is smoother and slower.
const NOISE_REDUCTION: f64 = 0.77;
/// Over full by this much, the sensitivity drops at once instead of backing off gently.
const SUDDEN: f64 = 1.5;

/// The panel's spectrum: measured only while a panel shows it, and read by the panel as it is
/// drawn.
#[derive(Clone)]
pub struct Shown {
    watchers: Watchers,
    levels: Arc<Mutex<Vec<f32>>>,
}

impl Shown {
    /// `widget` is what wants the bar widget's bands.
    pub fn beside(widget: &Watchers) -> Self {
        Self {
            watchers: widget.beside(),
            levels: Arc::default(),
        }
    }

    /// Measures the panel's bands until dropped.
    pub fn watch(&self) -> Watching {
        self.watchers.watch(|| {})
    }

    pub fn levels(&self) -> Vec<f32> {
        let levels = lock(&self.levels).clone();
        if levels.is_empty() {
            vec![0.0; PANEL_BARS]
        } else {
            levels
        }
    }

    /// Whether `levels` differ from those shown before.
    fn show(&self, levels: Vec<f32>) -> bool {
        let mut shown = lock(&self.levels);
        let changed = *shown != levels;
        *shown = levels;
        changed
    }
}

/// Measures for the bar widget while `feed` wants live levels, and for the panel while it shows
/// them. Silence is sent once rather than every frame.
pub fn start<S: Send + 'static>(feed: Feed<S>, shown: Shown) {
    let mut panel: Option<Analyser> = None;
    let spawned = supervisor::supervise("visualizer", move || {
        loop {
            shown.watchers.wait_either(feed.live_wanted());
            match capture(&feed, &shown, &mut panel) {
                Ended::Unwanted => return supervisor::Ended::Unwanted,
                Ended::Moved => debug!("default output changed, capturing it instead"),
                Ended::Unwatched => {
                    debug!("no spectrum is shown any longer");
                    shown.show(Vec::new());
                }
                Ended::Stopped => {
                    debug!("capture stopped, reconnecting");
                    shown.show(Vec::new());
                    return if !feed.wants_live() || feed.publish_live(vec![0.0; BARS]) {
                        supervisor::Ended::Lost
                    } else {
                        supervisor::Ended::Unwanted
                    };
                }
            }
        }
    });
    if let Err(error) = spawned {
        error!("visualizer failed to start: {error}");
    }
}

enum Ended {
    Unwanted,
    /// The default output changed; capture again right away.
    Moved,
    /// Neither the panel nor the bar shows it any longer.
    Unwatched,
    /// The connection failed or dropped; retry after a delay.
    Stopped,
}

fn iterate(mainloop: &mut Mainloop) -> bool {
    matches!(mainloop.iterate(true), IterateResult::Success(_))
}

/// `panel` is kept from one capture to the next, so the sensitivity it found holds each time the
/// panel opens again.
fn capture<S: Send + 'static>(
    feed: &Feed<S>,
    shown: &Shown,
    panel: &mut Option<Analyser>,
) -> Ended {
    let Some(mut mainloop) = Mainloop::new() else {
        return Ended::Stopped;
    };
    let Ok(mut context) = pulse::connect(&mut mainloop, "island visualizer") else {
        return Ended::Stopped;
    };

    let moved = Rc::new(Cell::new(false));
    let flag = moved.clone();
    context.set_subscribe_callback(Some(Box::new(move |_, _, _| flag.set(true))));
    context.subscribe(InterestMaskSet::SERVER, |_| {});

    let spec = Spec {
        format: Format::F32le,
        channels: 1,
        rate: RATE,
    };
    let Some(mut stream) = Stream::new(&mut context, "spectrum", &spec, None) else {
        return Ended::Stopped;
    };
    let attr = BufferAttr {
        maxlength: u32::MAX,
        tlength: u32::MAX,
        prebuf: u32::MAX,
        minreq: u32::MAX,
        fragsize: (HOP * size_of::<f32>()) as u32,
    };
    if stream
        .connect_record(
            Some("@DEFAULT_MONITOR@"),
            Some(&attr),
            StreamFlags::ADJUST_LATENCY | StreamFlags::DONT_INHIBIT_AUTO_SUSPEND,
        )
        .is_err()
    {
        return Ended::Stopped;
    }
    loop {
        if !iterate(&mut mainloop) {
            return Ended::Stopped;
        }
        match stream.get_state() {
            StreamState::Ready => break,
            StreamState::Failed | StreamState::Terminated => return Ended::Stopped,
            _ => {}
        }
    }
    debug!("capturing the default output");

    let mut widget: Option<Analyser> = None;
    let mut measuring = false;
    loop {
        if !iterate(&mut mainloop) || !matches!(context.get_state(), State::Ready) {
            return Ended::Stopped;
        }
        if moved.replace(false) {
            let _ = stream.disconnect();
            return Ended::Moved;
        }
        let watched = shown.watchers.watching();
        if feed.wants_live() != widget.is_some() {
            widget = widget.is_none().then(|| Analyser::new(BARS));
        }
        if widget.is_none() && !watched {
            let _ = stream.disconnect();
            return Ended::Unwatched;
        }
        if watched != measuring {
            measuring = watched;
            panel
                .get_or_insert_with(|| Analyser::new(PANEL_BARS))
                .restart();
            shown.show(Vec::new());
        }
        let drained = pulse::drain(&mut stream, |sample| {
            if measuring
                && let Some(analyser) = panel.as_mut()
                && let Some(levels) = analyser.push(sample)
                && shown.show(levels)
            {
                feed.panel_moved();
            }
            if let Some(analyser) = &mut widget
                && let Some(levels) = analyser.push(sample)
                && !feed.publish_live(levels)
            {
                return ControlFlow::Break(());
            }
            ControlFlow::Continue(())
        });
        match drained {
            Ok(ControlFlow::Continue(())) => {}
            Ok(ControlFlow::Break(())) => {
                let _ = stream.disconnect();
                return Ended::Unwanted;
            }
            Err(_) => return Ended::Stopped,
        }
    }
}

struct Analyser {
    ring: Vec<f32>,
    at: usize,
    since: usize,
    heard: bool,
    hann: Vec<f32>,
    bands: Vec<(usize, usize)>,
    eq: Vec<f64>,
    sens: f64,
    sens_init: bool,
    previous: Vec<f64>,
    peak: Vec<f64>,
    fall: Vec<f64>,
    memory: Vec<f64>,
    silent: bool,
    fft: Fft,
}

impl Analyser {
    fn new(count: usize) -> Self {
        let hann = (0..WINDOW)
            .map(|index| 0.5 - 0.5 * (2.0 * PI * index as f32 / (WINDOW - 1) as f32).cos())
            .collect();
        // Log-spaced band edges, each at least one FFT bin wide.
        let bin_hz = RATE as f32 / WINDOW as f32;
        let edge = |index: usize| LOW_HZ * (HIGH_HZ / LOW_HZ).powf(index as f32 / count as f32);
        let mut bands = Vec::with_capacity(count);
        let mut floor = (LOW_HZ / bin_hz).floor() as usize;
        for index in 0..count {
            let low = floor.max((edge(index) / bin_hz).round() as usize);
            let high = ((edge(index + 1) / bin_hz).round() as usize).max(low + 1);
            bands.push((low, high));
            floor = high;
        }
        // cava's EQ: normalise the huge FFT sums, boost treble by its upper edge^0.85, and average
        // over the band's width. cava feeds 16-bit sample values (±32768) where these are ±1.0
        // floats, so the same constants apply once scaled back up.
        const SIXTEEN_BIT: f64 = 32_768.0;
        let eq = bands
            .iter()
            .map(|&(low, high)| {
                let upper_hz = f64::from(high as f32 * bin_hz);
                SIXTEEN_BIT * upper_hz.powf(0.85)
                    / 2f64.powi(28)
                    / (WINDOW as f64).log2()
                    / (high - low) as f64
            })
            .collect();
        Self {
            ring: vec![0.0; WINDOW],
            at: 0,
            since: 0,
            heard: false,
            hann,
            bands,
            eq,
            sens: 1.0,
            sens_init: true,
            previous: vec![0.0; count],
            peak: vec![0.0; count],
            fall: vec![0.0; count],
            memory: vec![0.0; count],
            silent: false,
            fft: Fft::new(WINDOW),
        }
    }

    /// Starts measuring afresh, keeping the sensitivity found so far.
    fn restart(&mut self) {
        self.ring.fill(0.0);
        self.at = 0;
        self.since = 0;
        self.heard = false;
        for levels in [
            &mut self.previous,
            &mut self.peak,
            &mut self.fall,
            &mut self.memory,
        ] {
            levels.fill(0.0);
        }
        self.silent = false;
    }

    /// Adds one sample; every `HOP` samples returns new levels, unless still silent.
    fn push(&mut self, sample: f32) -> Option<Vec<f32>> {
        let sample = if sample.is_finite() { sample } else { 0.0 };
        self.heard |= sample != 0.0;
        self.ring[self.at] = sample;
        self.at = (self.at + 1) % WINDOW;
        self.since += 1;
        if self.since < HOP {
            return None;
        }
        self.since = 0;
        let silent_input = !std::mem::take(&mut self.heard);
        let levels = self.analyse(silent_input);
        let quiet = levels.iter().all(|level| *level <= 0.0);
        if quiet && self.silent {
            return None;
        }
        self.silent = quiet;
        Some(levels)
    }

    /// cava's pipeline (cavacore.c): summed band magnitudes with a treble-boosting EQ, auto
    /// sensitivity, gravity falloff and integral smoothing, with its frame-rate corrections.
    fn analyse(&mut self, silent_input: bool) -> Vec<f32> {
        let (re, im) = self.fft.buffers();
        for (index, (re, im)) in re.iter_mut().zip(im.iter_mut()).enumerate() {
            *re = self.ring[(self.at + index) % WINDOW] * self.hann[index];
            *im = 0.0;
        }
        self.fft.run();
        let (re, im) = self.fft.buffers();
        let mut out: Vec<f64> = self
            .bands
            .iter()
            .zip(&self.eq)
            .map(|(&(low, high), eq)| {
                let high = high.min(WINDOW / 2);
                let sum: f64 = (low..high)
                    .map(|bin| f64::from(re[bin]).hypot(f64::from(im[bin])))
                    .sum();
                sum * eq * self.sens
            })
            .collect();

        let framerate_mod = 66.0 / FRAMERATE;
        let gravity_mod = framerate_mod.powf(2.5) * 2.0 / NOISE_REDUCTION;
        let integral_mod = framerate_mod.powf(0.1);
        let mut overshoot = false;
        let mut highest: f64 = 0.0;
        for (index, value) in out.iter_mut().enumerate() {
            // Gravity: a falling bar keeps its last peak and drops with growing speed.
            if *value < self.previous[index] {
                *value = (self.peak[index]
                    * (1.0 - self.fall[index] * self.fall[index] * gravity_mod))
                    .max(0.0);
                self.fall[index] += 0.028;
            } else {
                self.peak[index] = *value;
                self.fall[index] = 0.0;
            }
            self.previous[index] = *value;
            // Integral: blend with the previous output so bars glide instead of jitter.
            *value += self.memory[index] * NOISE_REDUCTION / integral_mod;
            self.memory[index] = *value;
            highest = highest.max(*value);
            if *value > 1.0 {
                overshoot = true;
                *value = 1.0;
            }
        }
        // Auto sensitivity: back off on overshoot, creep up otherwise, quickly at first. The first
        // overshoot, and one far over full when it gets suddenly louder, brings the loudest band
        // straight back to full, rather than leaving every band pinned at the top for the
        // seconds cava's gentle backing off would take.
        if overshoot && (self.sens_init || highest > SUDDEN) {
            let scale = 1.0 / highest;
            self.sens *= scale;
            for level in self
                .memory
                .iter_mut()
                .chain(self.peak.iter_mut())
                .chain(self.previous.iter_mut())
            {
                *level *= scale;
            }
            self.sens_init = false;
        } else if overshoot {
            self.sens *= 1.0 - 0.02 * framerate_mod;
            self.sens_init = false;
        } else if !silent_input {
            self.sens *= 1.0 + 0.001 * framerate_mod;
            if self.sens_init {
                self.sens *= 1.0 + 0.1 * framerate_mod;
            }
        }
        out.into_iter()
            .map(|value| if value < 0.005 { 0.0 } else { value as f32 })
            .collect()
    }
}

/// In-place radix-2 FFT of a fixed power-of-two size, with precomputed twiddles and bit reversal.
struct Fft {
    re: Vec<f32>,
    im: Vec<f32>,
    cos: Vec<f32>,
    sin: Vec<f32>,
    reverse: Vec<usize>,
}

impl Fft {
    fn new(size: usize) -> Self {
        assert!(size.is_power_of_two());
        let bits = size.trailing_zeros();
        Self {
            re: vec![0.0; size],
            im: vec![0.0; size],
            cos: (0..size / 2)
                .map(|k| (-2.0 * PI * k as f32 / size as f32).cos())
                .collect(),
            sin: (0..size / 2)
                .map(|k| (-2.0 * PI * k as f32 / size as f32).sin())
                .collect(),
            reverse: (0..size)
                .map(|index| index.reverse_bits() >> (usize::BITS - bits))
                .collect(),
        }
    }

    fn buffers(&mut self) -> (&mut [f32], &mut [f32]) {
        (&mut self.re, &mut self.im)
    }

    fn run(&mut self) {
        let size = self.re.len();
        for index in 0..size {
            let swap = self.reverse[index];
            if swap > index {
                self.re.swap(index, swap);
                self.im.swap(index, swap);
            }
        }
        let mut span = 2;
        while span <= size {
            let half = span / 2;
            let stride = size / span;
            for start in (0..size).step_by(span) {
                for k in 0..half {
                    let (c, s) = (self.cos[k * stride], self.sin[k * stride]);
                    let (a, b) = (start + k, start + k + half);
                    let (br, bi) = (
                        self.re[b] * c - self.im[b] * s,
                        self.re[b] * s + self.im[b] * c,
                    );
                    self.re[b] = self.re[a] - br;
                    self.im[b] = self.im[a] - bi;
                    self.re[a] += br;
                    self.im[a] += bi;
                }
            }
            span *= 2;
        }
    }
}

#[cfg(test)]
#[path = "spectrum_test.rs"]
mod tests;
