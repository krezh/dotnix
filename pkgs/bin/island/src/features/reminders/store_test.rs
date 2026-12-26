use super::*;
use crate::{
    features::{notice::Post, reminders::worker::Worker},
    testing,
};

#[test]
fn overdue_reminders_survive_reopening_until_dismissed() {
    let path = testing::scratch("reminders").join("island.db");
    let db = Connection::open(&path).unwrap();
    for migration in MIGRATIONS {
        db.execute_batch(migration).unwrap();
    }
    let later = add(&db, 300, "later".into()).unwrap();
    let first = add(&db, 100, "first".into()).unwrap();
    let cancelled = add(&db, 100, "cancelled".into()).unwrap();
    let second = add(&db, 100, "second".into()).unwrap();
    assert!(remove(&db, cancelled.id).unwrap());
    assert!(!remove(&db, cancelled.id).unwrap());
    assert_eq!(
        Worker::default()
            .check(&db, 99, |_| panic!("early"))
            .unwrap(),
        Some(100)
    );
    drop(db);

    let db = Connection::open(&path).unwrap();
    let ids: Vec<_> = list(&db).unwrap().iter().map(|r| r.id).collect();
    assert_eq!(ids, [first.id, second.id, later.id]);
    let mut worker = Worker::default();
    let mut notices = Vec::new();
    let mut collect = |post| {
        let Post::Show(notice) = post else {
            panic!("expected reminder")
        };
        notices.push(notice.body);
    };
    assert_eq!(worker.check(&db, 200, &mut collect).unwrap(), Some(300));
    worker.dismiss(&first.id.to_string());
    assert_eq!(
        worker.check(&db, 201, |_| panic!("duplicate")).unwrap(),
        Some(300)
    );
    drop(db);

    let db = Connection::open(path).unwrap();
    let mut restarted = Worker::default();
    assert_eq!(restarted.check(&db, 299, &mut collect).unwrap(), Some(300));
    restarted.dismiss(&second.id.to_string());
    assert_eq!(restarted.check(&db, 300, &mut collect).unwrap(), None);
    assert_eq!(notices, ["first", "second", "second", "later"]);
    restarted.dismiss(&later.id.to_string());
    restarted.check(&db, 301, |_| panic!("duplicate")).unwrap();
    assert!(list(&db).unwrap().is_empty());
}
