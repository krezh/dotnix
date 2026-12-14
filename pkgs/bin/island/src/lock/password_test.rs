use super::{Password, ROOM};

#[test]
fn a_character_goes_whole_however_long() {
    let mut password = Password::default();
    password.push("a");
    password.push("å");
    password.push("🔒");
    password.pop();
    assert_eq!(password.bytes(), "aå".as_bytes());
    password.pop();
    assert_eq!(password.bytes(), b"a");
    password.pop();
    password.pop();
    assert!(password.is_empty());
}

#[test]
fn clearing_leaves_nothing_behind() {
    let mut password = Password::default();
    password.push("hunter2");
    password.clear();
    assert!(password.is_empty());
    assert!(password.bytes.iter().all(|byte| *byte == 0));
}

#[test]
fn it_never_outgrows_its_room() {
    let mut password = Password::default();
    assert!(!password.push(&"x".repeat(ROOM)));
    assert!(password.is_empty());
    assert!(password.push(&"x".repeat(ROOM - 1)));
    assert!(!password.push("x"));
}
