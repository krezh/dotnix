use super::{ITEMS, Item, Shows};
use crate::{
    lock::ground::Ground,
    portrait::{Ink, Part, Piece, Portrait},
};

fn bar() -> Portrait {
    let text = |rect, text: &str, size| Piece {
        rect,
        ink: Ink::Text {
            text: text.to_owned(),
            size,
            weight: 700,
            color: 0x00cd_d6f4,
            scrolling: None,
        },
    };
    Portrait {
        body: [992.0, 6.0, 576.0, 38.0],
        shown: true,
        parts: vec![
            Part {
                widget: "network".to_owned(),
                rect: [1300.0, 11.0, 40.0, 28.0],
                pieces: vec![Piece {
                    rect: [1306.0, 17.0, 16.0, 16.0],
                    ink: Ink::Glyph {
                        path: "/icons/wifi.svg".to_owned(),
                        color: 0x00cd_d6f4,
                    },
                }],
            },
            Part {
                widget: "clock".to_owned(),
                rect: [1400.0, 11.0, 100.0, 28.0],
                pieces: vec![
                    text([1404.0, 15.4, 44.0, 19.2], "18:24", 16.0),
                    text([1454.0, 17.2, 40.0, 15.6], "Wed 16", 13.0),
                ],
            },
        ],
        ..Portrait::default()
    }
}

#[test]
fn things_leave_the_bar_exactly_where_it_shows_them() {
    let ground = Ground::new((2560.0, 1440.0));
    let bar = bar();
    let clock = Item::Clock.in_bar(&bar, &ground);
    assert_eq!(clock.at, (1426.0, 25.0));
    assert!((clock.by * 170.0 * ground.k - 16.0).abs() < 0.001);
    let wifi = Item::Network.in_bar(&bar, &ground);
    assert_eq!(wifi.at, (1314.0, 25.0));
    assert!((wifi.by * 24.0 * ground.k - 16.0).abs() < 0.001);
    assert_eq!(Item::Suspend.in_bar(&bar, &ground).shown, 0.0);
}

#[test]
fn other_screens_show_the_time_and_the_date_alone() {
    let ground = Ground::new((1600.0, 900.0));
    let shows = Shows {
        song: true,
        art: true,
        artist: true,
        missed: true,
    };
    let shown: Vec<Item> = ITEMS
        .into_iter()
        .filter(|item| item.on_lock(&ground, false, &bar(), shows).shown > 0.0)
        .collect();
    assert_eq!(shown, [Item::Clock, Item::Date]);
}

#[test]
fn what_there_is_nothing_of_is_left_out() {
    let ground = Ground::new((1600.0, 900.0));
    let shown = |item: Item| item.on_lock(&ground, true, &bar(), Shows::default()).shown;
    assert_eq!(shown(Item::Title), 0.0);
    assert_eq!(shown(Item::Missed), 0.0);
    assert_eq!(shown(Item::Bluetooth), 0.0);
    assert_eq!(shown(Item::Network), 1.0);
}
