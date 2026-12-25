use std::time::{Duration, Instant};

use super::{COUNT_H, GAP, MOST, Pieces, Wanted};
use crate::{
    spring::Spring,
    stage::{COLLAPSED_H, SHAPE_SPRING, Shape},
};

const FRAME: f32 = 1.0 / 144.0;
const BAR_W: f32 = 300.0;
const WIDE: f32 = 520.0;

struct Scene {
    pieces: Pieces,
    w: Spring,
    h: Spring,
    now: Instant,
    wanted: Vec<Wanted>,
    next: usize,
}

fn card(id: usize, tall: f32) -> Wanted {
    Wanted {
        key: format!("card-{id}").into(),
        size: Shape { w: WIDE, h: tall },
        queues: true,
    }
}

impl Scene {
    fn new(alone: bool) -> Self {
        let mut pieces = Pieces::new();
        pieces.stand_alone(alone);
        let (w, h) = if alone {
            (0.0, 0.0)
        } else {
            (BAR_W, COLLAPSED_H)
        };
        Self {
            pieces,
            w: Spring::new(w, SHAPE_SPRING, 0.1),
            h: Spring::new(h, SHAPE_SPRING, 0.1),
            now: Instant::now(),
            wanted: Vec::new(),
            next: 0,
        }
    }

    fn sync(&mut self) {
        self.pieces.sync(&self.wanted, self.now);
    }

    fn come(&mut self, tall: f32) {
        self.wanted.insert(0, card(self.next, tall));
        self.next += 1;
        self.sync();
    }

    fn go(&mut self, at: usize) {
        self.wanted.remove(at);
        self.sync();
    }

    fn step(&mut self) {
        self.now += Duration::from_secs_f32(FRAME);
        self.pieces.advance(FRAME, 0.0, self.now);
        self.w.advance(FRAME, self.now);
        self.h.advance(FRAME, self.now);
        let bar = Shape {
            w: BAR_W,
            h: COLLAPSED_H,
        };
        let shape = if self.pieces.alone {
            Shape { w: 0.0, h: 0.0 }
        } else if self.wanted.is_empty() {
            bar
        } else {
            self.pieces.shape().unwrap_or(bar)
        };
        self.w.retarget(shape.w, SHAPE_SPRING);
        self.h.retarget(shape.h, SHAPE_SPRING);
        self.pieces.pose(Shape {
            w: self.w.value(),
            h: self.h.value(),
        });
    }

    fn run(&mut self, seconds: f32) {
        for _ in 0..(seconds / FRAME) as usize {
            self.step();
        }
    }

    /// Where each that is there to stay is, top to bottom.
    fn places(&self) -> Vec<f32> {
        let mut places: Vec<f32> = self
            .pieces
            .views()
            .iter()
            .filter(|view| !view.gone)
            .map(|view| view.at.1)
            .collect();
        places.sort_by(f32::total_cmp);
        places
    }

    /// At rest each is whole at its place, the count right below them.
    fn check_rest(&self) {
        assert!(self.pieces.is_settled(), "at rest");
        let mut y = 0.0;
        for (wanted, at) in self.wanted.iter().take(MOST).zip(self.places()) {
            assert!((at - y).abs() < 0.1, "{} at {at}, not {y}", wanted.key);
            y += wanted.size.h + GAP;
        }
        let shown = self.wanted.len().min(MOST);
        assert_eq!(self.places().len(), shown);
        assert!(self.pieces.views().iter().all(|view| view.opacity > 0.99));
        let waiting = self.wanted.len() - shown;
        assert_eq!(self.pieces.count().map_or(0, |count| count.count), waiting);
        let own = usize::from(!self.pieces.alone && shown > 0);
        let glass = shown - own + usize::from(waiting > 0);
        assert_eq!(self.pieces.glass().len(), glass);
        if let Some(count) = self.pieces.count() {
            assert!((count.at.1 - y).abs() < 0.1);
        }
        for piece in self.pieces.glass() {
            assert!(piece.blend < 0.01, "nothing joins them at rest");
        }
    }
}

#[test]
fn one_after_another_stand_apart_and_past_the_most_are_counted() {
    for alone in [false, true] {
        let mut scene = Scene::new(alone);
        for tall in [90.0, 64.0, 140.0, 90.0, 64.0] {
            scene.come(tall);
            scene.run(3.0);
            scene.check_rest();
        }
        while !scene.wanted.is_empty() {
            scene.go(0);
            scene.run(3.0);
            scene.check_rest();
        }
        assert!(scene.pieces.is_empty());
    }
}

#[test]
fn one_from_the_middle_leaves_the_others_in_place() {
    for alone in [false, true] {
        let mut scene = Scene::new(alone);
        for _ in 0..3 {
            scene.come(90.0);
            scene.run(2.0);
        }
        scene.go(1);
        scene.run(0.1);
        let gone: Vec<_> = scene
            .pieces
            .views()
            .iter()
            .filter(|view| view.gone)
            .collect();
        assert_eq!(gone.len(), 1);
        scene.run(3.0);
        scene.check_rest();
    }
}

#[test]
fn one_that_does_not_queue_always_shows_above() {
    let mut scene = Scene::new(false);
    for _ in 0..4 {
        scene.come(90.0);
    }
    scene.run(3.0);
    scene.wanted.insert(
        0,
        Wanted {
            queues: false,
            ..card(99, 48.0)
        },
    );
    scene.sync();
    scene.run(3.0);
    assert_eq!(scene.places().len(), MOST + 1);
    assert_eq!(scene.places()[1], 48.0 + GAP);
    assert_eq!(scene.pieces.count().map(|count| count.count), Some(1));
}

#[test]
fn nothing_shows_past_a_smaller_one_from_behind_it() {
    let mut scene = Scene::new(false);
    let small = Wanted {
        key: "small".into(),
        size: Shape { w: 200.0, h: 48.0 },
        queues: false,
    };
    scene.wanted.push(small);
    scene.sync();
    scene.run(3.0);
    scene.wanted.push(card(1, 90.0));
    scene.sync();
    scene.step();
    let [x, y, w, h] = scene.pieces.glass()[0].rect;
    assert!(w < 215.0 && x > -108.0, "{w} wide at once");
    assert!(y + h < 56.0, "down to {} at once", y + h);
    scene.run(3.0);
    assert_eq!(
        scene.pieces.glass()[0].rect,
        [-WIDE / 2.0, 56.0, WIDE, 90.0]
    );
    scene.go(1);
    while scene
        .pieces
        .glass()
        .iter()
        .any(|piece| piece.rect[1] > 20.0)
    {
        scene.step();
    }
    let left = scene
        .pieces
        .glass()
        .first()
        .map_or(0.0, |piece| piece.rect[2]);
    assert!(left < 260.0, "still {left} wide");
}

#[test]
fn several_at_once_come_as_the_newest_and_the_count_last() {
    for alone in [false, true] {
        for apart in [0, 1, 3] {
            let mut scene = Scene::new(alone);
            for tall in [64.0, 64.0, 64.0, 64.0, 140.0] {
                scene.come(tall);
                for _ in 0..apart {
                    scene.step();
                }
            }
            for _ in 0..500 {
                scene.step();
                let views = scene.pieces.views();
                assert!(views.iter().all(|view| !view.gone), "none leaves again");
                let shown = views.iter().filter(|view| view.opacity > 0.0).count();
                if scene
                    .pieces
                    .count()
                    .is_some_and(|count| count.opacity > 0.3)
                {
                    assert_eq!(shown, MOST, "the count is last");
                }
            }
            scene.run(1.0);
            scene.check_rest();
        }
    }
}

#[test]
fn glass_grows_however_close_together_they_come() {
    for alone in [false, true] {
        for apart in [0, 1, 3, 7, 11, 17, 29] {
            let mut scene = Scene::new(alone);
            scene.run(0.1);
            let glass = |scene: &Scene| -> Vec<[f32; 3]> {
                let pieces = scene.pieces.glass().iter();
                let bar = [0.0, scene.h.value(), scene.w.value()];
                pieces
                    .map(|piece| [piece.rect[1], piece.rect[3], piece.rect[2]])
                    .chain([bar])
                    .collect()
            };
            let mut was = glass(&scene);
            for frame in 0..400 {
                if frame % (apart + 1) == 0 && scene.next < 6 {
                    scene.come([64.0, 140.0][scene.next % 2]);
                }
                scene.step();
                let is = glass(&scene);
                for [y, h, w] in &is {
                    let middle = y + h / 2.0;
                    let grew = was.iter().any(|[y, h, wide]| {
                        (y - 12.0..y + h + 12.0).contains(&middle) && w - wide < 24.0
                    });
                    assert!(
                        grew || *w < 16.0,
                        "{apart} apart, frame {frame}: {w} wide at {y} at once"
                    );
                }
                was = is;
            }
        }
    }
}

#[test]
fn all_going_at_once_leave_smoothly_whatever_the_order() {
    for alone in [false, true] {
        for apart in [0, 1, 3] {
            for newest_first in [false, true] {
                let mut scene = Scene::new(alone);
                for tall in [64.0, 64.0, 64.0, 64.0, 140.0] {
                    scene.come(tall);
                }
                scene.run(3.0);
                let widest = |scene: &Scene| {
                    let pieces = scene.pieces.glass().iter().map(|piece| piece.rect[2]);
                    pieces.fold(scene.w.value(), f32::max)
                };
                let places: Vec<_> = scene.pieces.views().to_vec();
                let mut was = widest(&scene);
                for frame in 0..500 {
                    if apart == 0 {
                        scene.wanted.clear();
                        scene.sync();
                    } else if frame % apart == 0 && !scene.wanted.is_empty() {
                        let last = scene.wanted.len() - 1;
                        scene.go(if newest_first { 0 } else { last });
                    }
                    scene.step();
                    let is = widest(&scene);
                    assert!(was - is < 32.0, "frame {frame}: {was} wide to {is}");
                    was = is;
                    if alone && !newest_first {
                        for view in scene.pieces.views() {
                            let from = places.iter().find(|place| place.key == view.key);
                            let moved = from.map_or(0.0, |from| (from.at.1 - view.at.1).abs());
                            assert!(moved < 0.5, "frame {frame}: {} moved {moved}", view.key);
                        }
                    }
                }
                assert!(scene.pieces.is_empty());
            }
        }
    }
}

#[test]
fn those_leaving_are_not_pushed_down_by_those_drawn_out() {
    for alone in [false, true] {
        for leaving in [&[1][..], &[2], &[1, 2], &[0, 1, 2]] {
            let mut scene = Scene::new(alone);
            for tall in [64.0, 64.0, 64.0, 64.0, 140.0] {
                scene.come(tall);
            }
            scene.run(3.0);
            let places: Vec<_> = scene.pieces.views().to_vec();
            let foot = scene.pieces.count().unwrap().at.1;
            for at in leaving.iter().rev() {
                scene.wanted.remove(*at);
            }
            scene.sync();
            for frame in 0..500 {
                scene.step();
                for view in scene.pieces.views().iter().filter(|view| view.gone) {
                    let from = places.iter().find(|place| place.key == view.key).unwrap();
                    let down = view.at.1 - from.at.1;
                    assert!(down < 1.0, "frame {frame}: {} {down} down", view.key);
                }
                let sunk = scene.pieces.count().map_or(0.0, |count| count.at.1 - foot);
                assert!(
                    sunk < 6.0,
                    "frame {frame}: the count {sunk} down, {leaving:?} {alone}"
                );
            }
            scene.check_rest();
        }
    }
}

#[test]
fn those_that_come_in_turn_keep_their_order() {
    for alone in [false, true] {
        let mut scene = Scene::new(alone);
        for _ in 0..5 {
            scene.come(64.0);
        }
        scene.run(3.0);
        for _ in 0..4 {
            scene.come(64.0);
            for frame in 0..58 {
                scene.step();
                let place = |key: &str| {
                    let mut views = scene.pieces.views().iter();
                    views.find(|view| *view.key == *key && !view.gone)
                };
                for (at, one) in scene.wanted.iter().take(MOST).enumerate() {
                    let view = place(&one.key);
                    assert!(view.is_some(), "frame {frame}: {} has no glass", one.key);
                    let below = scene.wanted.get(at + 1).and_then(|one| place(&one.key));
                    if let (Some(view), Some(below)) = (view, below) {
                        assert!(view.at.1 <= below.at.1 + 0.1, "frame {frame}");
                    }
                }
            }
        }
        scene.run(3.0);
        scene.check_rest();
    }
}

#[test]
fn stands_alone_and_joins_the_bar_again_where_it_is() {
    let mut scene = Scene::new(false);
    for _ in 0..4 {
        scene.come(90.0);
        scene.run(2.0);
    }
    for alone in [true, false] {
        let before = scene.places();
        let shape = scene.pieces.stand_alone(alone).unwrap();
        scene.w.reset(shape.w);
        scene.h.reset(shape.h);
        scene.step();
        for (was, is) in before.iter().zip(scene.places()) {
            assert!((was - is).abs() < 0.5, "{was} to {is}");
        }
        scene.run(2.0);
        scene.check_rest();
    }
}

#[test]
fn joins_the_bar_again_from_below_a_droplet_kept_there() {
    let mut scene = Scene::new(true);
    scene.come(90.0);
    scene.come(64.0);
    for _ in 0..500 {
        scene.now += Duration::from_secs_f32(FRAME);
        scene.pieces.advance(FRAME, COLLAPSED_H + GAP, scene.now);
    }
    scene.pieces.pose(Shape { w: 0.0, h: 0.0 });
    let before = scene.places();
    assert!(scene.pieces.stand_alone(false).is_none());
    scene.w.reset(COLLAPSED_H);
    scene.h.reset(COLLAPSED_H);
    scene.step();
    for (was, is) in before.iter().zip(scene.places()) {
        assert!((was - is).abs() < 1.0, "{was} to {is}");
    }
    scene.run(3.0);
    scene.check_rest();
}

#[test]
fn never_jumps_however_they_come_and_go() {
    for seed in 0..24_u64 {
        let mut scene = Scene::new(seed % 2 == 0);
        let mut roll = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
        let mut random = |most: u64| {
            roll ^= roll << 13;
            roll ^= roll >> 7;
            roll ^= roll << 17;
            roll % most
        };
        for _ in 0..40 {
            if scene.wanted.is_empty() || (random(5) < 3 && scene.wanted.len() < 7) {
                scene.come([48.0, 64.0, 90.0, 140.0][random(4) as usize]);
            } else {
                let at = random(scene.wanted.len() as u64) as usize;
                scene.go(at);
            }
            for _ in 0..random(120) {
                let before: Vec<_> = scene.pieces.views().to_vec();
                scene.step();
                for view in scene.pieces.views() {
                    let same = |was: &&super::View| was.key == view.key && was.gone == view.gone;
                    let Some(was) = before.iter().find(same) else {
                        continue;
                    };
                    assert!(view.at.1.is_finite());
                    if view.opacity < 0.05 || was.opacity < 0.05 {
                        continue;
                    }
                    let moved = (view.at.1 - was.at.1).abs();
                    assert!(moved < 26.0, "seed {seed}: {} jumped {moved}", view.key);
                }
                for piece in scene.pieces.glass() {
                    assert!(piece.rect.iter().all(|part| part.is_finite()));
                    assert!(piece.radius <= piece.rect[2].min(piece.rect[3]) / 2.0 + COUNT_H);
                }
            }
        }
        scene.run(4.0);
        scene.check_rest();
    }
}

#[test]
fn a_wide_one_does_not_stick_out_from_behind_a_narrow_one() {
    let one = |key: &'static str, w: f32, h: f32, queues: bool| Wanted {
        key: key.into(),
        size: Shape { w, h },
        queues,
    };
    let question = one("question", 400.0, 160.0, false);
    let card = one("card", 520.0, 83.0, true);
    let mut pieces = Pieces::new();
    let mut now = Instant::now();
    let mut step = |pieces: &mut Pieces| {
        now += Duration::from_secs_f32(1.0 / 144.0);
        pieces.advance(1.0 / 144.0, 0.0, now);
        pieces.pose(question.size);
        now
    };
    pieces.sync(std::slice::from_ref(&question), step(&mut Pieces::new()));
    for _ in 0..300 {
        step(&mut pieces);
    }
    pieces.sync(&[question.clone(), card.clone()], step(&mut Pieces::new()));
    for _ in 0..300 {
        step(&mut pieces);
        for piece in pieces.glass() {
            let [_, y, w, _] = piece.rect;
            assert!(y > 130.0 || w < 440.0, "{w} wide at {y}");
        }
    }
    assert_eq!(pieces.glass()[0].rect[2], card.size.w);
}
