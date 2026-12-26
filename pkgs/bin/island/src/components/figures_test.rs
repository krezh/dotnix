use std::time::{Duration, Instant};

use super::{Figures, SHORTEST, TRAVEL, TURNING, rises, turns};

/// As if every character were 10 wide.
fn even(_: &str, at: usize) -> f32 {
    at as f32 * 10.0
}

fn drawn(figures: &Figures, now: Instant) -> Vec<(char, f32, f32)> {
    figures
        .pieces(now)
        .into_iter()
        .map(|piece| {
            let glyph = piece.text.chars().nth(piece.at).unwrap();
            (glyph, piece.off, piece.strength)
        })
        .collect()
}

fn settled(figures: &Figures, now: Instant) -> String {
    let pieces = drawn(figures, now);
    assert!(
        pieces
            .iter()
            .all(|(_, off, strength)| *off == 0.0 && *strength == 1.0)
    );
    pieces.iter().map(|(glyph, ..)| glyph).collect()
}

#[test]
fn only_numbers_turn() {
    assert!(turns("18:59", "19:00"));
    assert!(turns("9%", "10%"));
    assert!(turns("1.2 GB", "950 GB"));
    assert!(turns("15m before", "30m before"));
    assert!(!turns("950 KB", "1.0 MB"));
    assert!(!turns("Wed 23", "Thu 24"));
    assert!(!turns("", "5"));
    assert!(!turns("Off", "50%"));
}

#[test]
fn a_number_rises_or_falls_and_midnight_rises() {
    assert!(rises("18:59", "19:00"));
    assert!(rises("23:59", "00:00"));
    assert!(rises("95%", "100%"));
    assert!(!rises("100%", "95%"));
    assert!(rises("1,024", "2,000"));
    assert!(rises("-5°", "-4°"));
    assert!(!rises("-4°", "-5°"));
}

#[test]
fn a_changed_digit_comes_from_below_as_the_old_one_leaves_upward() {
    let now = Instant::now();
    let mut figures = Figures::new("18:11".into());
    figures.turn(&"18:12".into(), true, now);
    let start = drawn(&figures, now);
    assert_eq!(
        start[..4].iter().map(|piece| piece.0).collect::<String>(),
        "18:1"
    );
    assert!(
        start[..4]
            .iter()
            .all(|piece| piece.1 == 0.0 && piece.2 == 1.0)
    );
    assert_eq!(start[4], ('1', 0.0, 1.0));
    assert_eq!(start[5], ('2', TRAVEL, 0.0));
    let midway = drawn(&figures, now + TURNING / 8);
    assert!(midway[4].1 < 0.0 && midway[4].2 < 1.0);
    assert!(midway[5].1 > 0.0 && midway[5].2 > 0.0);
    assert!(figures.turning(now));
    assert!(!figures.turning(now + TURNING));
    assert_eq!(settled(&figures, now + TURNING), "18:12");
}

#[test]
fn a_falling_number_comes_from_above() {
    let now = Instant::now();
    let mut figures = Figures::new("50%".into());
    figures.turn(&"45%".into(), false, now);
    let midway = drawn(&figures, now + TURNING / 8);
    assert!(midway[0].1 > 0.0, "the old digit leaves downward");
    assert!(midway[1].1 < 0.0, "the new one comes from above");
}

#[test]
fn a_digit_more_or_less_moves_what_is_beside_it_evenly() {
    let now = Instant::now();
    let mut figures = Figures::new("Volume 9%".into());
    figures.turn(&"Volume 10%".into(), true, now);
    let start = figures.places(now, even);
    assert_eq!(
        start.last(),
        Some(&80.0),
        "the percent sign starts where it was"
    );
    assert_eq!(start[6], 60.0, "what comes before stays");
    let end = figures.places(now + TURNING, even);
    assert_eq!(end.last(), Some(&90.0));
    assert_eq!(settled(&figures, now + TURNING), "Volume 10%");

    let later = now + TURNING * 2;
    figures.turn(&"Volume 9%".into(), false, later);
    assert_eq!(figures.places(later, even).last(), Some(&90.0));
    let done = later + TURNING;
    assert_eq!(figures.places(done, even).last(), Some(&80.0));
    assert_eq!(settled(&figures, done), "Volume 9%");
}

#[test]
fn changing_again_on_the_way_never_jumps() {
    let mut now = Instant::now();
    let mut figures = Figures::new("95%".into());
    let texts = ["96%", "99%", "100%", "105%", "99%", "8%", "10%"];
    for pair in texts.windows(2) {
        figures.turn(&pair[0].into(), rises(figures.text(), pair[0]), now);
        now += Duration::from_millis(60);
        let percent = |figures: &Figures| *figures.places(now, even).last().unwrap();
        let before = percent(&figures);
        let strongest = drawn(&figures, now).len();
        figures.turn(&pair[1].into(), rises(pair[0], pair[1]), now);
        assert!((percent(&figures) - before).abs() < 0.1, "{pair:?}");
        assert!(drawn(&figures, now).len() >= strongest.min(2));
        now += Duration::from_millis(60);
    }
    assert_eq!(settled(&figures, now + TURNING), "10%");
}

#[test]
fn digits_changing_quickly_take_less_time() {
    let now = Instant::now();
    let mut figures = Figures::new("1".into());
    figures.turn(&"2".into(), true, now);
    let soon = now + Duration::from_millis(50);
    figures.turn(&"3".into(), true, soon);
    assert_eq!(
        drawn(&figures, soon + SHORTEST).last(),
        Some(&('3', 0.0, 1.0))
    );
}
