use std::time::{Duration, Instant};

use super::{Asks, Entry, Phase};
use crate::lock::{
    auth::Verdict,
    keyboard::{Keystroke, TypedBytes},
};

fn key(name: &str) -> Keystroke {
    match name {
        "enter" => Keystroke::Enter,
        "escape" => Keystroke::Escape,
        "backspace" => Keystroke::Backspace,
        _ => Keystroke::Typed(TypedBytes::from_str(name).unwrap()),
    }
}

fn sent(asks: Asks) -> Option<Vec<u8>> {
    match asks {
        Asks::Check(password) => Some(password.bytes().to_vec()),
        Asks::Nothing => None,
    }
}

fn typed(entry: &mut Entry, text: &str, now: Instant) {
    for letter in text.chars() {
        entry.key(&key(&letter.to_string()), now);
    }
}

#[test]
fn enter_sends_what_was_typed_and_nothing_when_empty() {
    let now = Instant::now();
    let mut entry = Entry::new(now, Duration::ZERO);
    assert_eq!(sent(entry.key(&key("enter"), now)), None);
    typed(&mut entry, "abc", now);
    entry.key(&key("backspace"), now);
    assert_eq!(
        sent(entry.key(&key("enter"), now)).as_deref(),
        Some(&b"ab"[..])
    );
    assert_eq!(entry.phase, Phase::Checking);
}

#[test]
fn a_wrong_password_is_counted_and_typing_moves_on() {
    let now = Instant::now();
    let mut entry = Entry::new(now, Duration::ZERO);
    typed(&mut entry, "a", now);
    entry.key(&key("enter"), now);
    entry.answered(Verdict::Wrong, now);
    assert_eq!(entry.says(now).unwrap(), "Wrong password · 1 try");
    assert_eq!(entry.count(), 0);
    typed(&mut entry, "b", now);
    assert_eq!(entry.phase, Phase::Locked);
    assert_eq!(entry.says(now), None);
    entry.key(&key("enter"), now);
    entry.answered(Verdict::Wrong, now);
    assert_eq!(entry.says(now).unwrap(), "Wrong password · 2 tries");
}

#[test]
fn what_is_typed_during_a_check_is_tried_next() {
    let now = Instant::now();
    let mut entry = Entry::new(now, Duration::ZERO);
    typed(&mut entry, "a", now);
    entry.key(&key("enter"), now);
    typed(&mut entry, "right", now);
    entry.key(&key("enter"), now);
    let next = entry.answered(Verdict::Wrong, now);
    assert_eq!(sent(next).as_deref(), Some(&b"right"[..]));
    entry.answered(Verdict::Right, now);
    assert_eq!(entry.phase, Phase::Leaving);
}

#[test]
fn any_key_takes_the_lock_back_only_during_grace() {
    let now = Instant::now();
    let grace = Duration::from_secs(3);
    let mut entry = Entry::new(now, grace);
    assert_eq!(entry.says(now).unwrap(), "Move to go back");
    entry.key(&key("x"), now);
    assert_eq!(entry.phase, Phase::Leaving);

    let mut entry = Entry::new(now, grace);
    let later = now + grace;
    entry.key(&key("x"), later);
    assert_eq!(entry.phase, Phase::Locked);
    assert_eq!(entry.count(), 1);
}

#[test]
fn ending_the_grace_keeps_the_lock_until_the_password() {
    let now = Instant::now();
    let mut entry = Entry::new(now, Duration::from_secs(3));
    entry.end_grace();
    assert_eq!(entry.grace(now), None);
    entry.key(&key("x"), now);
    assert_eq!(entry.phase, Phase::Locked);
    assert_eq!(entry.count(), 1);
}

#[test]
fn leaving_gives_way_to_open_after_the_lock_has_opened() {
    let now = Instant::now();
    let mut entry = Entry::new(now, Duration::ZERO);
    entry.leave(now);
    assert!(!entry.tick(now));
    let then = entry.next_tick().unwrap();
    assert!(entry.tick(then));
    assert!(!entry.on());
}

#[test]
fn a_login_screen_says_who_logs_in() {
    let now = Instant::now();
    let mut entry = Entry::new(now, Duration::ZERO);
    assert_eq!(entry.says(now).as_deref(), Some("Enter password"));
    entry.name = Some("krezh".to_owned());
    assert_eq!(entry.says(now).as_deref(), Some("krezh"));
    typed(&mut entry, "a", now);
    assert_eq!(entry.says(now), None);
    entry.caps = true;
    entry.key(&key("backspace"), now);
    assert_eq!(entry.says(now).as_deref(), Some("Caps Lock is on"));
}
