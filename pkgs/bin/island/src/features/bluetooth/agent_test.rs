use super::{Asked, Question, passkey};

#[test]
fn a_passkey_reads_as_two_groups_of_three() {
    assert_eq!(passkey(48_219), "048 219");
    assert_eq!(passkey(999_999), "999 999");
}

#[test]
fn only_the_question_still_asked_takes_an_answer() {
    let mut asked = Asked::default();
    let path = zbus::OwnedObjectPath::try_from("/org/bluez/hci0/dev_00").unwrap();
    let first = asked.ask(&path, Question::Compare("123 456".to_owned()));
    let second = asked.ask(&path, Question::Pair);
    asked.answer(first, true);
    assert_eq!(asked.current.as_ref().map(|ask| ask.id), Some(second));
    asked.answer(second, false);
    assert!(asked.current.is_none());
}

#[test]
fn a_question_left_unanswered_is_a_no() {
    let mut asked = Asked::default();
    let path = zbus::OwnedObjectPath::try_from("/org/bluez/hci0/dev_00").unwrap();
    let (reply, answer) = futures::channel::oneshot::channel();
    asked.ask(&path, Question::Service("Input".to_owned()));
    asked.reply = Some(reply);
    asked.clear();
    assert!(!zbus::block_on(answer).unwrap_or(false));
}

#[test]
fn only_a_code_to_type_waits_for_nothing() {
    assert!(!Question::Type("123 456".to_owned()).waits());
    assert!(Question::Compare("123 456".to_owned()).waits());
    assert!(Question::Pair.waits());
    assert!(Question::Service("Input".to_owned()).waits());
}
