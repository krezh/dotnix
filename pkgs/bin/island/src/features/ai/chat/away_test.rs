use super::Away;

#[test]
fn a_reply_finishing_unseen_waits_as_done_until_the_chat_opens() {
    let working = Away::Seen.next(true, false, false);
    assert_eq!(working, Away::Working);
    let done = working.next(false, false, false);
    assert_eq!(done, Away::Done);
    assert_eq!(done.next(false, false, false), Away::Done);
    assert_eq!(done.next(false, false, true), Away::Seen);
}

#[test]
fn a_reply_failing_unseen_waits_as_failed() {
    assert_eq!(Away::Working.next(false, true, false), Away::Failed);
}

#[test]
fn nothing_waits_while_the_chat_is_open() {
    assert_eq!(Away::Seen.next(true, false, true), Away::Seen);
    assert_eq!(Away::Seen.next(false, false, true), Away::Seen);
    assert!(!Away::Seen.waits());
}

#[test]
fn an_idle_closed_chat_stays_seen() {
    assert_eq!(Away::Seen.next(false, false, false), Away::Seen);
}

#[test]
fn asking_again_while_done_goes_back_to_working() {
    assert_eq!(Away::Done.next(true, false, false), Away::Working);
}
