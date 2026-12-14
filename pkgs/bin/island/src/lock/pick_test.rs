use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use super::Pick;

/// Two sessions, the second picked, its list open with the pointer on the first row.
fn open() -> (Pick, Arc<AtomicUsize>) {
    let chosen = Arc::new(AtomicUsize::new(1));
    let mut pick = Pick::new(vec!["Plasma".to_owned(), "Niri".to_owned()], chosen.clone());
    pick.open_on_first_row();
    (pick, chosen)
}

#[test]
fn a_row_picks_its_session() {
    let (mut pick, chosen) = open();
    pick.press();
    assert!(pick.release());
    assert_eq!(chosen.load(Ordering::Relaxed), 0);
}

#[test]
fn a_fixed_pick_keeps_its_session() {
    let (mut pick, chosen) = open();
    pick.fix(true);
    assert!(!pick.open);
    pick.open = true;
    assert!(!pick.is_over());
    pick.press();
    pick.release();
    assert_eq!(chosen.load(Ordering::Relaxed), 1);

    pick.fix(false);
    pick.open = true;
    pick.press();
    assert!(pick.release());
    assert_eq!(chosen.load(Ordering::Relaxed), 0);
}
