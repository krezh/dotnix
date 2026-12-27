use super::{AgendaRow, Battery, GREEN, MAUVE, Tooltip, tip};

fn rows(level: Option<u8>, charging: bool, chatmix: Option<i64>) -> Vec<AgendaRow> {
    let Tooltip::Details { heading, rows } = tip(&Battery {
        name: "Arctis".to_owned(),
        level,
        charging,
        chatmix,
    }) else {
        panic!("expected headset details")
    };
    assert_eq!(&*heading, "Arctis");
    rows
}

#[test]
fn charging_takes_priority_over_low_and_can_have_no_percentage() {
    for level in [Some(1), None] {
        let shown = rows(level, true, Some(64));
        assert_eq!(shown[0].tag.as_deref(), Some("Charging"));
        assert_eq!(shown[0].color, GREEN);
        assert_eq!(&*shown[1].title, "Balanced");
    }
    assert_eq!(&*rows(None, true, None)[0].title, "—");
}

#[test]
fn low_and_missing_mix_are_independent() {
    for mix in [None, Some(-1), Some(129)] {
        let shown = rows(Some(0), false, mix);
        assert_eq!(shown.len(), 1);
        assert_eq!(shown[0].tag.as_deref(), Some("Low"));
    }
}

#[test]
fn mix_shows_the_same_independent_levels_as_sound() {
    for (dial, expected) in [(32, "Game 100% · Chat 50%"), (96, "Game 50% · Chat 100%")] {
        let shown = rows(Some(90), false, Some(dial));
        assert_eq!(&*shown[1].title, expected);
        assert_eq!(shown[1].color, MAUVE);
    }
}
