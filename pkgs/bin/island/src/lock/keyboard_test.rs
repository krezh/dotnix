use std::time::Instant;

use smithay_client_toolkit::seat::keyboard::{KeyEvent, Keysym};

use super::{Keyboard, Keystroke, TypedBytes};
use crate::gpu::{KEY_PACE, wipe_event};

fn event(raw_code: u32, keysym: Keysym, utf8: Option<&str>) -> KeyEvent {
    KeyEvent {
        time: 0,
        raw_code,
        keysym,
        utf8: utf8.map(str::to_owned),
    }
}

#[test]
fn press_classifies_lock_keys_and_wipes_event_text() {
    let now = Instant::now();
    let mut keyboard = Keyboard::default();

    let mut typed_event = event(30, Keysym::a, Some("a"));
    wipe_event(&mut typed_event);
    assert!(typed_event.utf8.is_none());

    let pressed = keyboard
        .press(event(30, Keysym::a, Some("a")), now)
        .unwrap();
    assert_eq!(
        pressed,
        Keystroke::Typed(TypedBytes::from_str("a").unwrap())
    );
    assert_eq!(
        keyboard.repeat(now + KEY_PACE.0),
        Some(Keystroke::Typed(TypedBytes::from_str("a").unwrap()))
    );
    keyboard.release(event(30, Keysym::a, None));
    assert!(keyboard.next().is_none());

    assert_eq!(
        keyboard.press(event(28, Keysym::Return, Some("\r")), now),
        Some(Keystroke::Enter)
    );
    assert!(keyboard.next().is_none());

    assert_eq!(
        keyboard.press(event(1, Keysym::Escape, Some("\u{1b}")), now),
        Some(Keystroke::Escape)
    );
    assert!(keyboard.next().is_none());

    assert_eq!(
        keyboard.press(event(14, Keysym::BackSpace, Some("\u{8}")), now),
        Some(Keystroke::Backspace)
    );
    keyboard.modifiers.ctrl = true;
    assert_eq!(
        keyboard.press(event(14, Keysym::BackSpace, None), now),
        Some(Keystroke::Clear)
    );
    assert_eq!(
        keyboard.press(event(22, Keysym::u, Some("\u{15}")), now),
        Some(Keystroke::Clear)
    );
    assert_eq!(
        keyboard.press(event(30, Keysym::a, Some("a")), now),
        Some(Keystroke::Other)
    );
    keyboard.modifiers.ctrl = false;

    assert_eq!(keyboard.press(event(42, Keysym::Shift_L, None), now), None);

    assert!(
        keyboard
            .press(event(45, Keysym::x, Some("x")), now)
            .is_some()
    );
    assert!(keyboard.next().is_some());
    assert_eq!(keyboard.press(event(42, Keysym::Shift_L, None), now), None);
    assert!(keyboard.next().is_none());
    assert!(keyboard.repeat(now + KEY_PACE.0).is_none());
}

#[test]
fn typed_bytes_accepts_long_composed_utf8_and_rejects_control_or_overflow() {
    assert!(TypedBytes::from_str("").is_none());
    assert!(TypedBytes::from_str("\n").is_none());
    assert!(TypedBytes::from_str("a\x00b").is_none());
    let composed = "é".repeat(128);
    assert_eq!(composed.len(), 256);
    assert_eq!(TypedBytes::from_str(&composed).unwrap().as_str(), composed);
    assert!(TypedBytes::from_str(&"x".repeat(super::ROOM + 1)).is_none());
    assert_eq!(TypedBytes::from_str("🔒").unwrap().as_str(), "🔒");
}

#[test]
fn debug_never_shows_the_typed_bytes() {
    let typed = Keystroke::Typed(TypedBytes::from_str("hunter2").unwrap());
    assert_eq!(format!("{typed:?}"), "Typed(TypedBytes(..))");
}
