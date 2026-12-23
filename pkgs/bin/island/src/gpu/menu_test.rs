use super::{Menu, MenuNode, cut};

fn menu() -> Menu {
    Menu::new("tray".to_owned(), MenuNode::empty(), Box::new(|_| {}), 0.0)
}

#[test]
fn rows_scroll_no_further_than_they_reach() {
    let mut menu = menu();
    menu.scroll(40.0);
    assert_eq!(menu.scrolled, 0.0);
    menu.reach = 100.0;
    menu.scroll(40.0);
    assert_eq!(menu.scrolled, 40.0);
    menu.scroll(500.0);
    assert_eq!(menu.scrolled, 100.0);
    menu.scroll(-500.0);
    assert_eq!(menu.scrolled, 0.0);
}

#[test]
fn other_contents_start_at_the_top() {
    let mut menu = menu();
    menu.reach = 100.0;
    menu.scroll(40.0);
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
