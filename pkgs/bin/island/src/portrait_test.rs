use super::{Ink, Part, Piece, Portrait, Shot, showing};
use crate::wm::{Monitor, Place, Special, Window};

fn monitor() -> Monitor {
    Monitor {
        name: "DP-1".to_owned(),
        x: 0,
        y: 0,
        width: 2560,
        height: 1440,
        focused: true,
        active: Some("1".to_owned()),
        fullscreen: false,
        workspaces: Vec::new(),
        specials: vec![Special {
            name: "music".to_owned(),
            urgent: false,
            open: true,
        }],
    }
}

fn window(monitor: &str, place: Place, x: i32) -> Window {
    Window {
        address: String::new(),
        id: String::new(),
        class: String::new(),
        title: String::new(),
        place,
        monitor: monitor.to_owned(),
        x,
        y: 50,
        width: 100,
        height: 100,
        floating: false,
        urgent: false,
    }
}

fn workspace(id: &str) -> Place {
    Place::Workspace {
        id: id.to_owned(),
        name: id.to_owned(),
    }
}

#[test]
fn only_windows_on_show_are_told() {
    let windows = [
        window("DP-1", workspace("1"), 1),
        window("DP-1", workspace("2"), 2),
        window("DP-2", workspace("1"), 3),
        window("DP-1", Place::Special("music".to_owned()), 4),
        window("DP-1", Place::Special("mail".to_owned()), 5),
    ];
    let shown: Vec<f32> = showing(&monitor(), &windows)
        .iter()
        .map(|rect| rect[0])
        .collect();
    assert_eq!(shown, [1.0, 4.0]);
}

#[test]
fn a_portrait_survives_the_bus_but_for_its_pixels() {
    let portrait = Portrait {
        output: "DP-1".to_owned(),
        parts: vec![Part {
            widget: "clock".to_owned(),
            rect: [1.0, 2.0, 3.0, 4.0],
            pieces: vec![Piece {
                rect: [1.5, 2.0, 3.0, 4.0],
                ink: Ink::Text {
                    text: "18:24".to_owned(),
                    size: 16.0,
                    weight: 700,
                    color: 0x00cd_d6f4,
                    scrolling: Some(12.5),
                },
            }],
        }],
        shot: Some(Shot {
            rect: [0.0, 0.0, 2.0, 1.0],
            size: [2, 1],
            pixels: Vec::new(),
        }),
        ..Portrait::default()
    };
    let sent = serde_json::to_string(&portrait).unwrap();
    assert_eq!(serde_json::from_str::<Portrait>(&sent).unwrap(), portrait);
}
