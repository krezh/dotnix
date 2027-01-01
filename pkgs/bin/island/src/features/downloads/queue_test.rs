use std::fs;

use super::*;
use crate::testing::scratch;

const LINK: &str = "https://h.org/a.bin";

/// One under way whose file holds `part`.
fn begun(dir: &Path) -> Entry {
    let path = dir.join("a.bin");
    fs::write(&path, "part").unwrap();
    let mut entry = Entry::new(1, LINK.to_owned(), dir.to_owned());
    entry.started();
    entry.hear(News::File(path));
    entry
}

#[test]
fn one_that_completed_is_finished_with_its_whole_size() {
    let dir = scratch("downloads-done");
    let mut entry = begun(&dir);
    entry.hear(News::Progress {
        done: 1,
        total: 9,
        rate: 5,
    });
    assert_eq!((entry.shown.done, entry.shown.rate), (1, 5));
    entry.hear(News::Complete(dir.join("a.bin")));
    assert!(entry.ended(Some(0), false, 70));
    assert_eq!(
        entry.shown.stage,
        Stage::Finished {
            at: 70,
            gone: false
        }
    );
    assert_eq!((entry.shown.total, entry.shown.rate), (4, 0));
}

#[test]
fn a_file_elsewhere_is_never_taken_for_its_own() {
    let dir = scratch("downloads-elsewhere");
    let mut entry = Entry::new(1, LINK.to_owned(), dir);
    entry.started();
    entry.hear(News::File(PathBuf::from("/etc/passwd")));
    entry.hear(News::Complete(PathBuf::from("/etc/passwd")));
    assert_eq!(entry.path, None);
    entry.ended(Some(0), false, 0);
    assert!(!entry.shown.is_finished());
}

#[test]
fn pausing_and_going_on_wait_for_the_engine_to_end() {
    let mut entry = begun(&scratch("downloads-pause"));
    entry.pause();
    entry.hear(News::Progress {
        done: 2,
        total: 9,
        rate: 5,
    });
    assert_eq!((&entry.shown.stage, entry.shown.rate), (&Stage::Paused, 0));
    assert!(!entry.ended(Some(0), true, 0));
    assert_eq!(entry.shown.stage, Stage::Paused);
    assert!(entry.paused);

    entry.go_on();
    entry.started();
    entry.pause();
    entry.go_on();
    assert!(!entry.ended(Some(0), true, 0));
    assert_eq!(
        entry.shown.stage,
        Stage::Waiting,
        "gone on with before it ended"
    );
}

#[test]
fn one_stopped_from_outside_is_not_paused_for_good() {
    let mut entry = begun(&scratch("downloads-outside"));
    assert!(!entry.ended(Some(0), false, 0));
    assert_eq!(entry.shown.stage, Stage::Paused);
    assert!(!entry.paused);
}

#[test]
fn a_failed_one_says_why() {
    let mut entry = begun(&scratch("downloads-why"));
    entry.hear(News::Failed("HTTP 403".to_owned()));
    assert!(entry.ended(Some(22), false, 0));
    assert_eq!(
        entry.shown.stage,
        Stage::Failed("the server does not allow it".to_owned())
    );
}

#[test]
fn it_goes_on_only_with_the_file_it_left_and_the_engine_s_record() {
    let dir = scratch("downloads-again");
    let mut entry = begun(&dir);
    assert!(entry.ended(Some(6), false, 0));
    assert_eq!(entry.start(true), Start::Resume("a.bin".to_owned()));
    assert_eq!(entry.start(false), Start::Over("a.bin".to_owned()));
    entry.code = CANNOT_RESUME;
    assert_eq!(entry.start(true), Start::Over("a.bin".to_owned()));

    let other = dir.join("other");
    fs::write(&other, "someone else's").unwrap();
    fs::rename(&other, dir.join("a.bin")).unwrap();
    assert_eq!(entry.start(true), Start::Fresh);
    assert_eq!(entry.unfinished(), None, "so it is not removed");
}

#[test]
fn the_longest_waiting_goes_next() {
    let mut queue = Queue::default();
    for id in 1..=3 {
        queue.add(Entry::new(id, LINK.to_owned(), PathBuf::from("/d")));
    }
    queue.find_mut(1).unwrap().pause();
    assert_eq!(queue.next(|_| true), Some(2));
    assert_eq!(queue.next(|id| id != 2), Some(3));
    assert_eq!(queue.next(|_| false), None);
}

#[test]
fn an_id_is_never_given_twice() {
    let mut queue = Queue::default();
    assert_eq!(queue.next_id(500), 500);
    queue.add(Entry::new(500, LINK.to_owned(), PathBuf::from("/d")));
    assert_eq!(queue.next_id(500), 501);
    assert_eq!(queue.next_id(-1), 501);
}

#[test]
fn a_finished_file_moved_away_is_noticed() {
    let dir = scratch("downloads-gone");
    let mut entry = begun(&dir);
    entry.hear(News::Complete(dir.join("a.bin")));
    entry.ended(Some(0), false, 0);
    let mut queue = Queue::default();
    queue.add(entry);
    let gone = |queue: &Queue| {
        matches!(
            queue.entries[0].shown.stage,
            Stage::Finished { gone: true, .. }
        )
    };
    queue.look();
    assert!(!gone(&queue));
    fs::remove_file(dir.join("a.bin")).unwrap();
    queue.look();
    assert!(gone(&queue));
}
