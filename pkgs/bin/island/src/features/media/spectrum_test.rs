use super::{Analyser, BARS, Fft, HOP, PANEL_BARS, RATE, WINDOW};
use std::f32::consts::PI;

#[test]
fn fft_finds_a_pure_tone_in_its_bin() {
    let mut fft = Fft::new(64);
    {
        let (re, _) = fft.buffers();
        for (index, value) in re.iter_mut().enumerate() {
            *value = (2.0 * PI * 5.0 * index as f32 / 64.0).sin();
        }
    }
    fft.run();
    let (re, im) = fft.buffers();
    let magnitude = |bin: usize| (re[bin] * re[bin] + im[bin] * im[bin]).sqrt();
    let loudest = (0..32)
        .max_by(|a, b| magnitude(*a).total_cmp(&magnitude(*b)))
        .unwrap();
    assert_eq!(loudest, 5);
    assert!((magnitude(5) - 32.0).abs() < 0.01);
}

#[test]
fn a_low_tone_lights_the_low_bands_and_silence_settles_to_zero() {
    let mut analyser = Analyser::new(BARS);
    let mut last = Vec::new();
    for index in 0..WINDOW * 4 {
        let sample = 0.5 * (2.0 * PI * 80.0 * index as f32 / RATE as f32).sin();
        if let Some(levels) = analyser.push(sample) {
            last = levels;
        }
    }
    assert_eq!(last.len(), BARS);
    let loudest = (0..BARS)
        .max_by(|a, b| last[*a].total_cmp(&last[*b]))
        .unwrap();
    assert!(
        loudest <= 1,
        "80 Hz should peak in the lowest bands, got band {loudest}: {last:?}"
    );
    assert!(last[BARS - 1] < last[loudest]);

    let mut quiet = None;
    for _ in 0..HOP * 60 {
        if let Some(levels) = analyser.push(0.0) {
            quiet = Some(levels);
        }
    }
    assert!(quiet.is_some_and(|levels| levels.iter().all(|level| *level == 0.0)));
    assert!(
        (0..HOP * 4).all(|_| analyser.push(0.0).is_none()),
        "silence is reported once, not every frame"
    );
}

fn loud(index: usize) -> f32 {
    [60.0, 120.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0]
        .iter()
        .map(|hz| 0.12 * (2.0 * PI * hz * index as f32 / RATE as f32).sin())
        .sum()
}

#[test]
fn loud_sound_does_not_pin_the_bands_at_the_top() {
    let mut analyser = Analyser::new(PANEL_BARS);
    let mut last = Vec::new();
    for index in 0..WINDOW + HOP * 15 {
        if let Some(levels) = analyser.push(loud(index)) {
            last = levels;
        }
    }
    let pinned = last.iter().filter(|level| **level >= 0.999).count();
    assert!(
        pinned <= 2,
        "{pinned} of {PANEL_BARS} bands are pinned at the top half a second in: {last:?}"
    );
}

/// Pink-ish noise: white noise through a gentle low pass, as music and speech roughly are.
fn noise(seed: &mut u32, held: &mut f32) -> f32 {
    *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    let white = (*seed >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0;
    *held = 0.97 * *held + 0.03 * white;
    *held * 6.0
}

#[test]
fn steady_noise_leaves_room_between_the_bands() {
    let mut analyser = Analyser::new(PANEL_BARS);
    let (mut seed, mut held) = (1, 0.0);
    let mut frames = Vec::new();
    for _ in 0..RATE as usize * 6 {
        if let Some(levels) = analyser.push(noise(&mut seed, &mut held)) {
            frames.push(levels);
        }
    }
    let last = frames.last().cloned().unwrap_or_default();
    let pinned = last.iter().filter(|level| **level >= 0.95).count();
    assert!(
        pinned <= 4,
        "{pinned} of {PANEL_BARS} bands near the top after six seconds: {last:?}"
    );
}

#[test]
fn a_sudden_loud_part_does_not_pin_the_bands() {
    let mut analyser = Analyser::new(PANEL_BARS);
    let quiet = |index: usize| loud(index) * 0.05;
    for index in 0..RATE as usize * 3 {
        analyser.push(quiet(index));
    }
    let mut last = Vec::new();
    for index in 0..HOP * 8 {
        if let Some(levels) = analyser.push(loud(index)) {
            last = levels;
        }
    }
    let pinned = last.iter().filter(|level| **level >= 0.999).count();
    assert!(
        pinned <= 2,
        "{pinned} of {PANEL_BARS} bands pinned a quarter second after it got loud: {last:?}"
    );
}

#[test]
fn opening_again_keeps_the_sensitivity_found() {
    let mut analyser = Analyser::new(PANEL_BARS);
    for index in 0..WINDOW + HOP * 60 {
        analyser.push(loud(index));
    }
    let found = analyser.sens;
    analyser.restart();
    assert_eq!(analyser.sens, found);
    assert!(analyser.memory.iter().all(|level| *level == 0.0));
}

#[test]
fn the_panel_gets_its_own_number_of_bands() {
    let mut analyser = Analyser::new(PANEL_BARS);
    let mut last = Vec::new();
    for index in 0..WINDOW * 2 {
        let sample = 0.5 * (2.0 * PI * 440.0 * index as f32 / RATE as f32).sin();
        if let Some(levels) = analyser.push(sample) {
            last = levels;
        }
    }
    assert_eq!(last.len(), PANEL_BARS);
}
