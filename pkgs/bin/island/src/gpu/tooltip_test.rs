use super::*;
use crate::theme::{BLUE, GREEN, MAUVE, RED, YELLOW};

const SCALES: [f32; 3] = [1.0, 1.5, 2.0];

fn bars(marks: &[Mark]) -> Vec<[f32; 4]> {
    marks
        .iter()
        .filter_map(|mark| match mark {
            Mark::Shape(rect, _, _) if rect[2] == BAR_W => Some(*rect),
            _ => None,
        })
        .collect()
}

fn rules(marks: &[Mark]) -> usize {
    marks
        .iter()
        .filter(|mark| matches!(mark, Mark::Rule(_)))
        .count()
}

#[test]
fn meters_line_up_across_groups() {
    let account = |label: &str, percent: u8, left: &str| {
        Tooltip::named("Account").row(
            Row::meter(label.to_owned(), BLUE, format!("{percent}%"), percent)
                .quiet(left.to_owned()),
        )
    };
    let tooltip = account("5h", 100, "resets in 9m").and(account("Weekly", 8, "resets in 6d 23h"));
    let mut painter = Painter::new();
    for scale in SCALES {
        let (marks, width, _) = Layout::new(&mut painter, scale).of(&tooltip);
        let tracks: Vec<_> = marks
            .iter()
            .filter_map(|mark| match mark {
                Mark::Shape(rect, tint, _) if *tint == color(SURFACE1) => Some(*rect),
                _ => None,
            })
            .collect();
        assert_eq!(tracks.len(), 2);
        assert_eq!(tracks[0][0], tracks[1][0]);
        assert_eq!(bars(&marks)[0][0], bars(&marks)[1][0]);
        // Only between the two: a meter sits right under its account's name.
        assert_eq!(rules(&marks), 1);
        let ends: Vec<f32> = marks
            .iter()
            .filter_map(|mark| match mark {
                Mark::Text(line, (x, _), SUBTEXT0) if *x > tracks[0][0] => Some(x + line.width),
                _ => None,
            })
            .collect();
        assert_eq!(ends.len(), 2);
        assert!(ends.iter().all(|end| (end - width).abs() < 0.01));
    }
}

#[test]
fn every_row_has_a_bar_and_figures_share_the_right_edge() {
    let tooltip = Tooltip::named("Sound")
        .pill("Low", RED)
        .row(Row::new("Output", BLUE, "Desk speakers").pill("42%", GREEN))
        .row(Row::new("Input", MAUVE, "Mic").pill("Muted", YELLOW));
    let mut painter = Painter::new();
    for scale in SCALES {
        let (marks, width, _) = Layout::new(&mut painter, scale).of(&tooltip);
        let bars = bars(&marks);
        assert_eq!(bars.len(), 2);
        assert_eq!(bars[0][0], bars[1][0]);
        assert_eq!(rules(&marks), 1);
        let pills: Vec<_> = marks
            .iter()
            .filter_map(|mark| match mark {
                Mark::Shape(rect, tint, _) if rect[3] == TAG_H => Some((rect, tint)),
                _ => None,
            })
            .collect();
        assert_eq!(pills.len(), 3);
        for ((rect, tint), wanted) in pills.into_iter().zip([RED, GREEN, YELLOW]) {
            assert!((rect[0] + rect[2] - width).abs() < 0.01);
            assert_eq!(*tint, tinted(wanted, TAG_ALPHA));
        }
    }
}

#[test]
fn groups_of_rows_stand_further_apart() {
    let row = || Row::new("Power", YELLOW, "3.92 V");
    let mut painter = Painter::new();
    let tooltip = Tooltip::named("Pad").rows([row(), row()]).apart([row()]);
    let (marks, _, _) = Layout::new(&mut painter, 1.0).of(&tooltip);
    let bars = bars(&marks);
    assert_eq!(bars[1][1] - bars[0][1], LINE_H + ROW_GAP);
    assert_eq!(bars[2][1] - bars[1][1], LINE_H + APART_GAP);
}

#[test]
fn long_words_wrap_beside_a_bar_as_tall_as_them() {
    let long = "a long answer that goes on ".repeat(12);
    let tooltips = [
        Tooltip::fact(Row::new("Molt", RED, long.as_str()).pill("Cannot check", RED)),
        Tooltip::named(long.as_str())
            .note("note")
            .pill("Playing", GREEN),
        Tooltip::named("Molt")
            .row(Row::new(long.as_str(), RED, long.as_str()).detail(long.as_str())),
    ];
    let mut painter = Painter::new();
    for tooltip in tooltips {
        let (marks, width, height) = Layout::new(&mut painter, 1.0).of(&tooltip);
        assert!(width <= room());
        assert!(height > LINE_H);
        for bar in bars(&marks) {
            assert!(bar[3] > LINE_H && bar[1] + bar[3] <= height);
        }
        for mark in &marks {
            if let Mark::Text(line, (x, y), _) = mark {
                assert!(x + line.width <= width + 0.01 && *y < height);
            }
        }
    }
}
