use super::{Counted, MIGRATIONS, add_to, days};
use crate::db;

fn counted(interface: &str, rx: u64, tx: u64) -> Counted {
    Counted {
        interface: interface.to_owned(),
        rx,
        tx,
    }
}

#[test]
fn what_went_by_between_islands_is_counted() {
    let db = db::memory(MIGRATIONS);
    let used = || days(&db, "2026-01-01").unwrap();
    add_to(&db, "2026-01-01", "a", &[counted("eth0", 500, 50)]).unwrap();
    assert_eq!(used(), []);
    add_to(&db, "2026-01-01", "a", &[counted("eth0", 700, 60)]).unwrap();
    assert_eq!(used(), [("2026-01-01".to_owned(), 200, 10)]);

    add_to(&db, "2026-01-02", "b", &[counted("eth0", 30, 3)]).unwrap();
    assert_eq!(used()[1], ("2026-01-02".to_owned(), 30, 3));
    add_to(
        &db,
        "2026-01-02",
        "b",
        &[counted("eth0", 10, 1), counted("wlan0", 5, 5)],
    )
    .unwrap();
    assert_eq!(used()[1], ("2026-01-02".to_owned(), 45, 9));
}
