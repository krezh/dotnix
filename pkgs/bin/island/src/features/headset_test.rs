use super::{BLUE, Battery, GREEN, MAUVE, Row, tip};

fn rows(level: Option<u8>, charging: bool, chatmix: Option<i64>) -> Vec<Row> {
    let tooltip = tip(&Battery {
        name: "Arctis".to_owned(),
        level,
        charging,
        chatmix,
    });
    assert_eq!(tooltip.groups()[0].name(), "Arctis");
    tooltip.groups()[0].rows().to_vec()
}

fn end(row: &Row) -> Option<(&str, u32)> {
    row.end().map(|figure| (figure.text(), figure.color()))
}

#[test]
fn charging_takes_priority_over_low_and_can_have_no_percentage() {
    for level in [Some(1), None] {
        let shown = rows(level, true, Some(64));
        assert_eq!(end(&shown[0]), Some(("Charging", GREEN)));
        assert_eq!(shown[0].color(), GREEN);
        assert_eq!(shown[1].value(), "Balanced");
        assert_eq!(end(&shown[1]), None);
    }
    assert_eq!(rows(None, true, None)[0].value(), "—");
}

#[test]
fn low_and_missing_mix_are_independent() {
    for mix in [None, Some(-1), Some(129)] {
        let shown = rows(Some(0), false, mix);
        assert_eq!(shown.len(), 1);
        assert_eq!(end(&shown[0]).map(|(text, _)| text), Some("Low"));
    }
}

#[test]
fn mix_shows_the_side_turned_down() {
    for (dial, side, color) in [(32, "Chat", MAUVE), (96, "Game", BLUE)] {
        let shown = rows(Some(90), false, Some(dial));
        assert_eq!(shown[1].value(), side);
        assert_eq!(end(&shown[1]), Some(("50%", color)));
        assert_eq!(shown[1].color(), MAUVE);
    }
}
