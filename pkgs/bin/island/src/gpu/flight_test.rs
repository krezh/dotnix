use std::time::{Duration, Instant};

use super::{Flight, left_behind};
use crate::merge::Split;

const BAR: [f32; 4] = [500.0, 8.0, 400.0, 38.0];
const DROP: (f32, f32) = (408.0, 488.0);

fn settle(flight: &mut Flight) {
    let mut now = Instant::now();
    for _ in 0..200 {
        now += Duration::from_millis(16);
        flight.advance(0.016, now);
    }
    assert!(flight.is_settled());
}

#[test]
fn a_panel_starts_as_its_droplet_and_ends_in_the_middle() {
    let mut flight = Flight::from_droplet(DROP, (500.0, 900.0));
    assert_eq!(flight.body(BAR), [408.0, 8.0, 80.0, 38.0]);
    assert_eq!(flight.bar(BAR, 24.0), BAR);

    flight.head(None);
    settle(&mut flight);
    let panel = [450.0, 8.0, 500.0, 600.0];
    assert_eq!(flight.body(panel), panel);
    let bar = flight.bar(panel, 24.0);
    assert!(bar[0] >= panel[0] + 24.0);
    assert!(bar[0] + bar[2] <= panel[0] + panel[2] - 24.0);
}

#[test]
fn a_closing_panel_lands_on_its_droplet() {
    let mut flight = Flight::from_middle(400.0);
    flight.head(Some((DROP, (500.0, 900.0))));
    settle(&mut flight);
    assert_eq!(flight.body(BAR), [408.0, 8.0, 80.0, 38.0]);
    assert_eq!(flight.bar(BAR, 24.0), BAR);
}

#[test]
fn droplets_between_the_island_and_the_bar_stand_free() {
    let between = Split {
        x: 450.0,
        width: 38.0,
        waist: 3.0,
        thread: 2.0,
        anchor: 500.0,
        cut: Some(600.0),
    };
    let mut chain = vec![between];
    left_behind(BAR, [300.0, 8.0, 80.0, 38.0], &mut chain);
    assert_eq!((chain[0].x, chain[0].width), (500.0, 400.0));
    assert_eq!((chain[1].waist, chain[1].thread), (0.0, 0.0));
    assert_eq!(chain[1].cut, None);
}
