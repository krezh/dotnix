use std::time::Instant;

use super::Motion;
use crate::features::{
    Local,
    media::mpris::{Players, Track},
};

fn playing(title: &str) -> Players {
    Players::sample(
        vec![Track::sample("spotify", title, true, Some(200.0))],
        Some(0),
    )
}

fn settle(motion: &mut Motion) {
    for _ in 0..600 {
        motion.advance(1.0 / 120.0, Instant::now());
    }
}

#[test]
fn a_new_track_is_dealt_on_from_the_way_it_was_skipped() {
    let mut motion = Motion::default();
    motion.sync(&playing("One"), false);
    assert!(motion.leaving.is_none());
    motion.skip = -1.0;
    motion.sync(&playing("Two"), true);
    assert_eq!(motion.dir, -1.0);
    assert!(motion.swap() < 0.01);
    assert_eq!(
        motion.leaving.as_ref().map(|left| left.title.as_str()),
        Some("One")
    );
    settle(&mut motion);
    assert!(motion.is_settled());
    assert!(motion.leaving.is_none());
    assert!((motion.swap() - 1.0).abs() < 0.01);
}

#[test]
fn opening_on_a_track_does_not_deal_it_on() {
    let mut motion = Motion::default();
    motion.sync(&playing("One"), true);
    assert!(motion.leaving.is_none());
    assert!(motion.is_settled());
}

#[test]
fn every_player_stopping_folds_the_card_into_its_row() {
    let mut motion = Motion::default();
    motion.sync(&playing("One"), false);
    let mut stopped = Track::sample("spotify", "One", false, Some(200.0));
    stopped.stopped = true;
    let players = Players::sample(vec![stopped], None);
    motion.sync(&players, true);
    assert_eq!(
        motion.shown(&players).map(|track| track.title.as_str()),
        Some("One")
    );
    settle(&mut motion);
    assert!((motion.fold() - 1.0).abs() < 0.01);
    assert!(
        motion.leaving.is_none(),
        "folding keeps the same track, so nothing is dealt"
    );
}

#[test]
fn the_tint_eases_the_short_way_round_the_hue() {
    let mut motion = Motion::default();
    let mut track = Track::sample("spotify", "One", true, Some(200.0));
    track.tint = Some(crate::theme::PEACH);
    motion.sync(&Players::sample(vec![track.clone()], Some(0)), false);
    track.title = "Two".to_owned();
    track.tint = Some(crate::theme::BLUE);
    motion.sync(&Players::sample(vec![track], Some(0)), true);
    settle(&mut motion);
    let [r, g, b] = [16, 8, 0].map(|shift| (motion.tint() >> shift) & 0xff);
    let [er, eg, eb] = [16, 8, 0].map(|shift| (crate::theme::BLUE >> shift) & 0xff);
    for (got, want) in [(r, er), (g, eg), (b, eb)] {
        assert!(got.abs_diff(want) <= 2, "{:06x}", motion.tint());
    }
}

#[test]
fn a_seek_sweeps_the_playhead_from_where_it_was() {
    let mut motion = Motion::default();
    motion.sync(&playing("One"), false);
    let mut moved = Track::sample("spotify", "One", true, Some(200.0));
    moved.position = 150.0;
    motion.sync(&Players::sample(vec![moved], Some(0)), true);
    assert!(
        motion.head() < -0.5,
        "the playhead starts back where it was"
    );
    settle(&mut motion);
    assert!(motion.head().abs() < 0.01);
}
