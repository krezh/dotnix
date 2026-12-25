use super::{Away, Reply};

const QUIET: Reply = Reply {
    busy: false,
    asking: false,
    failed: false,
};
const BUSY: Reply = Reply {
    busy: true,
    ..QUIET
};
const ASKING: Reply = Reply {
    asking: true,
    ..BUSY
};
const FAILED: Reply = Reply {
    failed: true,
    ..QUIET
};

#[test]
fn a_reply_finishing_unseen_waits_as_done_until_the_chat_opens() {
    let working = Away::Seen.next(BUSY, false);
    assert_eq!(working, Away::Working);
    let done = working.next(QUIET, false);
    assert_eq!(done, Away::Done);
    assert_eq!(done.next(QUIET, false), Away::Done);
    assert_eq!(done.next(QUIET, true), Away::Seen);
}

#[test]
fn a_reply_failing_unseen_waits_as_failed() {
    assert_eq!(Away::Working.next(FAILED, false), Away::Failed);
}

#[test]
fn nothing_waits_while_the_chat_is_open() {
    assert_eq!(Away::Seen.next(BUSY, true), Away::Seen);
    assert_eq!(Away::Seen.next(QUIET, true), Away::Seen);
    assert!(!Away::Seen.waits());
}

#[test]
fn an_idle_closed_chat_stays_seen() {
    assert_eq!(Away::Seen.next(QUIET, false), Away::Seen);
}

#[test]
fn asking_again_while_done_goes_back_to_working() {
    assert_eq!(Away::Done.next(BUSY, false), Away::Working);
}

#[test]
fn a_question_asked_unseen_waits_until_it_is_answered_or_the_chat_opens() {
    let asking = Away::Working.next(ASKING, false);
    assert_eq!(asking, Away::Asking);
    assert!(asking.waits());
    assert_eq!(asking.next(ASKING, false), Away::Asking);
    assert_eq!(asking.next(BUSY, false), Away::Working);
    assert_eq!(asking.next(FAILED, false), Away::Failed);
    assert_eq!(asking.next(ASKING, true), Away::Seen);
    assert_eq!(Away::Seen.next(ASKING, false), Away::Asking);
}
