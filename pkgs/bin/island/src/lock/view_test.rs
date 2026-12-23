use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

use super::{Item, Shared, Song, View};
use crate::{
    lock::{
        clock::Clock, entry::Entry, entry::Phase, field::Field, pick::Pick, settings::Settings,
    },
    screensaver::Face,
};

const FRAME: Duration = Duration::from_millis(16);

fn shared(now: Instant) -> Shared {
    Shared {
        entry: Entry::new(now, Duration::ZERO),
        field: Field::new(now),
        clock: Clock::new(),
        song: Song::default(),
        has_song: false,
        missed: 0,
        grace: Duration::ZERO,
        settings: Settings::default(),
    }
}

fn view() -> View {
    let mut view = View::new("DP-1", (1600.0, 900.0), None, 1.0);
    view.main = true;
    view
}

/// How far down the time, the date and the field are.
fn heights(view: &View) -> [f32; 3] {
    [
        view.flight(Item::Clock).y.at(),
        view.flight(Item::Date).y.at(),
        view.field.middle().1,
    ]
}

fn run(view: &mut View, frames: u32, now: &mut Instant) {
    for _ in 0..frames {
        *now += FRAME;
        view.advance(FRAME.as_secs_f32(), *now);
    }
}

#[test]
fn everything_lands_where_it_goes_and_stands_still() {
    let mut now = Instant::now();
    let mut shared = shared(now);
    let mut view = view();
    let bar = heights(&view);
    view.aim(&shared, true, now);
    for _ in 0..250 {
        run(&mut view, 1, &mut now);
        let [clock, date, field] = heights(&view);
        assert!(clock <= date && date <= field, "none passes another");
    }
    assert!(view.is_settled());
    assert_eq!(heights(&view), [304.0, 424.0, 532.0]);
    view.aim(&shared, true, now);
    assert!(view.is_settled());
    run(&mut view, 10, &mut now);
    assert_eq!(heights(&view), [304.0, 424.0, 532.0]);

    shared.entry.phase = Phase::Open;
    view.aim(&shared, true, now);
    for _ in 0..69 {
        run(&mut view, 1, &mut now);
        let date = view.flight(Item::Date).place();
        let tall = Item::Date.size() * date.by;
        assert_eq!(
            view.inside(date.at.1, tall),
            1.0,
            "the glass keeps the date"
        );
    }
    assert!(view.landed(), "it is back before the session is given back");
    run(&mut view, 200, &mut now);
    assert!(view.is_settled());
    assert_eq!(heights(&view), bar);
}

#[test]
fn the_rest_is_pulled_along_by_the_time() {
    let mut now = Instant::now();
    let shared = shared(now);
    let mut view = view();
    let face = Face::at((1600.0, 900.0), Duration::ZERO, false);
    view.take_over(&shared, Some(&face), now);
    let start = heights(&view);
    run(&mut view, 20, &mut now);
    assert_eq!(heights(&view), start, "it waits for the screensaver");
    assert!(view.rise());
    view.aim(&shared, true, now);
    run(&mut view, 12, &mut now);
    let left = |view: &View| {
        let mut left = [304.0, 424.0, 532.0];
        for (to, at) in left.iter_mut().zip(heights(view)) {
            *to = at - *to;
        }
        left
    };
    let [clock, date, field] = left(&view);
    let gone = |index: usize, left: f32| 1.0 - left / (start[index] - [304.0, 424.0, 532.0][index]);
    assert!(gone(0, clock) > gone(1, date) && gone(1, date) > gone(2, field));
    run(&mut view, 250, &mut now);
    assert!(view.is_settled());
    assert_eq!(left(&view), [0.0; 3]);
}

/// Runs `view` from when it arrives until it pours.
fn pour(view: &mut View, shared: &Shared, now: &mut Instant) {
    view.arrive(shared, *now);
    let mut frames = 0;
    while !view.rise() {
        run(view, 1, now);
        frames += 1;
        assert!(frames < 100, "it pours");
    }
    view.aim(shared, true, *now);
}

#[test]
fn a_login_screen_starts_as_the_square_the_splash_leaves() {
    let mut now = Instant::now();
    let shared = shared(now);
    for (size, scale) in [((1600.0, 900.0), 1.0), ((2560.0, 1440.0), 1.0)] {
        let mut view = View::new("DP-1", size, None, scale);
        view.main = true;
        view.arrive(&shared, now);
        let k = size.1 / 900.0;
        let square = [752.0, 382.0, 96.0, 96.0].map(|side| side * k);
        for _ in 0..12 {
            let sheet = view.sheet(&shared.settings, scale);
            let mut sides = sheet.body.iter().zip(square);
            assert!(sides.all(|(side, to)| (side - to).abs() < 0.01));
            assert_eq!(sheet.corner, (20.0 * k, 2.0));
            assert_eq!(sheet.splash.map(|splash| splash.behind), Some(0.0));
            view.aim(&shared, true, now);
            assert!(!view.rise() && !view.is_settled(), "it holds for the time");
            run(&mut view, 1, &mut now);
        }
        let clock = view.flight(Item::Clock).place();
        assert!(clock.shown > 0.5 && clock.at.1 == 430.0 * k);
        assert_eq!(view.field.strength(), 0.0);
    }
}

#[test]
fn a_login_screen_pours_out_of_the_square_and_lands_as_the_lock() {
    let mut now = Instant::now();
    let shared = shared(now);
    let mut view = view();
    pour(&mut view, &shared, &mut now);
    for _ in 0..250 {
        run(&mut view, 1, &mut now);
        let sheet = view.sheet(&shared.settings, 1.0);
        let [x, y, w, h] = sheet.body;
        let covers = x < 0.0 && y < 0.0 && x + w > 1600.0 && y + h > 900.0;
        assert!(sheet.splash.is_some() || covers, "no wallpaper beside it");
        let [clock, date, field] = heights(&view);
        assert!(clock <= date && date <= field, "none passes another");
    }
    assert!(view.is_settled());
    assert!(view.sheet(&shared.settings, 1.0).splash.is_none());
    assert_eq!(heights(&view), [304.0, 424.0, 532.0]);
    assert_eq!(view.words.value(), 1.0);
}

#[test]
fn logging_in_takes_the_glass_up_to_the_bar_rather_than_the_square() {
    let mut now = Instant::now();
    let mut shared = shared(now);
    let mut view = view();
    pour(&mut view, &shared, &mut now);
    run(&mut view, 200, &mut now);
    shared.entry.phase = Phase::Open;
    view.aim(&shared, true, now);
    run(&mut view, 250, &mut now);
    assert!(view.landed());
    assert_eq!(
        view.sheet(&shared.settings, 1.0).body,
        [512.0, 6.0, 576.0, 38.0]
    );
}

#[test]
fn the_session_picked_stays_from_the_password_sent_until_it_is_refused() {
    let now = Instant::now();
    let mut shared = shared(now);
    let mut view = view();
    let chosen = Arc::new(AtomicUsize::new(1));
    view.pick = Some(Pick::new(
        vec!["Plasma".to_owned(), "Niri".to_owned()],
        chosen.clone(),
    ));
    let open = |view: &mut View| view.pick.as_mut().unwrap().open_on_first_row();
    let click = |view: &mut View, shared: &Shared| {
        view.press(&shared.entry);
        view.release(&shared.entry);
    };

    for phase in [Phase::Checking, Phase::Leaving, Phase::Open] {
        shared.entry.phase = phase;
        open(&mut view);
        click(&mut view, &shared);
        assert_eq!(chosen.load(Ordering::Relaxed), 1, "{phase:?}");
        open(&mut view);
        view.aim(&shared, true, now);
        assert!(!view.pick.as_ref().unwrap().open, "{phase:?}");
    }

    shared.entry.phase = Phase::Refused;
    view.aim(&shared, true, now);
    open(&mut view);
    click(&mut view, &shared);
    assert_eq!(chosen.load(Ordering::Relaxed), 0);
}
