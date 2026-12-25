use super::*;

#[test]
fn each_sounds_as_it_was_picked() {
    let picked = [
        (Sound::Rise, 36_000, [0.1403, -0.217, 0.011]),
        (Sound::Glass, 45_600, [-0.1156, -0.1049, -0.1172]),
        (Sound::Wood, 26_400, [0.161, 0.0159, -0.0692]),
        (Sound::Drop, 21_600, [-0.1844, 0.1116, -0.0165]),
        (Sound::Settle, 38_400, [-0.1484, 0.1618, 0.0231]),
    ];
    for (sound, length, heard) in picked {
        let samples = sound.samples().unwrap();
        assert_eq!(samples.len(), length, "{sound:?}");
        for (index, expected) in [1000, 6000, 12_000].into_iter().zip(heard) {
            let sample = samples[index];
            assert!(
                (sample - expected).abs() < 0.001,
                "{sound:?} at {index}: {sample}, not {expected}"
            );
        }
    }
}

#[test]
fn starts_and_ends_silent_without_clipping() {
    for samples in Sound::ALL.into_iter().filter_map(Sound::samples) {
        assert!(samples[0].abs() < 1e-6);
        assert!(samples[samples.len() - 1].abs() < 1e-6);
        assert!(samples.iter().all(|sample| sample.abs() < 0.5));
    }
}

#[test]
fn off_makes_no_sound() {
    assert!(Sound::Off.samples().is_none());
}

#[test]
fn every_name_leads_back_to_its_sound() {
    for sound in Sound::ALL {
        assert_eq!(Sound::named(sound.name()), Some(sound));
    }
    assert_eq!(Sound::named("gong"), None);
}
