use super::*;
use crate::tooltip::MeterRow;

#[test]
fn meter_columns_align_across_groups_and_wrapped_labels() {
    let group = |label: &str, percent: u8, detail: &str| MeterGroup {
        icon: PathBuf::new(),
        title: "Account".into(),
        color: TEXT,
        notes: Vec::new(),
        rows: vec![MeterRow {
            label: label.into(),
            percent,
            value: format!("{percent}%").into(),
            color: ACCENT,
            detail_label: "Resets in".into(),
            detail: detail.into(),
        }],
    };
    let groups = [
        group("5h", 100, "9m"),
        group("Weekly\nExtended", 8, "6d 23h"),
    ];
    let mut painter = Painter::new();
    let row = (SMALL_SIZE * LEADING).round();
    for scale in [1.0, 1.5, 2.0] {
        let (marks, width, _) = meters(&mut painter, &groups, Some("Updated just now"), row, scale);
        let mut tracks = Vec::new();
        let mut values = Vec::new();
        let mut details = Vec::new();
        for mark in marks {
            match mark {
                Mark::Shape(rect, tint, _) if tint == color(SURFACE1) => tracks.push(rect),
                Mark::Text(line, (x, y), ACCENT) => values.push((x + line.width, y)),
                Mark::Text(line, (x, y), SUBTEXT0) => details.push((x, x + line.width, y)),
                _ => {}
            }
        }
        assert_eq!(tracks.len(), 2);
        assert_eq!(tracks[0][0], tracks[1][0]);
        assert_eq!(tracks[0][2], tracks[1][2]);
        assert_eq!(tracks[0][3], 3.0);
        assert!((values[0].0 - values[1].0).abs() < 0.01);
        // The last two dim lines of each row are its detail label and value.
        let footer = details.pop().unwrap();
        assert!((footer.1 - width).abs() < 0.01);
        let mut start = None;
        for (track, (end, y)) in tracks.iter().zip(values) {
            let mut cells = details.iter().filter(|cell| cell.2 == y).rev();
            let right = cells.next().unwrap();
            let left = cells.next().unwrap();
            assert!((right.1 - width).abs() < 0.01);
            assert_eq!(left.0, *start.get_or_insert(left.0));
            assert!(left.0 >= end + COLUMN_GAP - 0.01);
            assert!(right.0 >= left.1 + RULE_GAP - 0.01);
            let center = y + SMALL_SIZE * 0.6;
            assert!((track[1] + track[3] / 2.0 - center).abs() <= 0.51);
        }
    }
}

#[test]
fn status_tags_share_a_right_edge_and_keep_the_row_color() {
    let rows = [
        AgendaRow::new("Output", "Desk speakers", crate::theme::BLUE).tagged("42%"),
        AgendaRow::new("Input", "Mic", crate::theme::MAUVE).tagged("Muted"),
    ];
    let mut painter = Painter::new();
    let row = (SMALL_SIZE * LEADING).round();
    for scale in [1.0, 1.5, 2.0] {
        let (marks, width, _) = agenda(&mut painter, "Sound", &rows, row, scale, true);
        let mut pills = marks.iter().filter_map(|mark| match mark {
            Mark::Shape(rect, tint, _) if rect[3] == TAG_H => Some((rect, tint)),
            _ => None,
        });
        for entry in &rows {
            let (rect, tint) = pills.next().unwrap();
            assert!((rect[0] + rect[2] - width).abs() < 0.01);
            assert_eq!(*tint, tinted(entry.color, TAG_ALPHA));
        }
    }
}
