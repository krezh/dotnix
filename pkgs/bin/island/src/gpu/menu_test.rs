use super::{Menu, MenuNode, cut};

fn menu() -> Menu {
    Menu::new("tray".to_owned(), MenuNode::empty(), Box::new(|_| {}), 0.0)
}

#[test]
fn rows_scroll_no_further_than_they_reach() {
    let mut menu = menu();
    menu.scroll(40.0, true);
    assert_eq!(menu.scrolled, 0.0);
    menu.reach = 100.0;
    menu.scroll(40.0, true);
    assert_eq!(menu.scrolled, 40.0);
    menu.scroll(500.0, true);
    assert_eq!(menu.scrolled, 100.0);
    menu.scroll(-500.0, true);
    assert_eq!(menu.scrolled, 0.0);
}

#[test]
fn other_contents_start_at_the_top() {
    let mut menu = menu();
    menu.reach = 100.0;
    menu.scroll(40.0, true);
    menu.replace("other".to_owned(), MenuNode::empty(), Box::new(|_| {}), 0.0);
    assert_eq!(menu.scrolled, 0.0);
}

#[test]
fn a_row_scrolled_out_of_sight_cannot_be_clicked() {
    assert_eq!(cut([0.0, 10.0, 50.0, 20.0], 40.0, 100.0), None);
    assert_eq!(
        cut([0.0, 30.0, 50.0, 20.0], 40.0, 100.0),
        Some([0.0, 40.0, 50.0, 10.0])
    );
    assert_eq!(cut([0.0, 100.0, 50.0, 20.0], 40.0, 100.0), None);
}

#[test]
fn wheel_steps_accumulate_and_settle() {
    let mut menu = menu();
    let now = std::time::Instant::now();
    menu.reach = 200.0;
    menu.scroll(69.0, false);
    menu.advance(0.175, now);
    assert!((68.0..69.0).contains(&menu.scrolled));
    menu.scroll(69.0, false);
    menu.advance(0.5, now);
    assert_eq!(menu.scrolled, 138.0);
    assert!(menu.wheel.is_none());
}

#[test]
fn reversing_discards_pending_travel_and_touch_takes_over() {
    let mut menu = menu();
    let now = std::time::Instant::now();
    menu.reach = 300.0;
    menu.scroll(207.0, false);
    menu.advance(0.04, now);
    let at = menu.scrolled;
    menu.scroll(-69.0, false);
    menu.advance(0.02, now);
    assert!(menu.scrolled < at);
    let at = menu.scrolled;
    menu.scroll(5.0, true);
    menu.advance(0.5, now);
    assert_eq!(menu.scrolled, at + 5.0);
}
