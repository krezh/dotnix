use super::{RawBind, dispatcher_name, keybind};
use crate::wm::Held;

fn raw(json: &str) -> RawBind {
    serde_json::from_str(json).unwrap()
}

#[test]
fn names_dispatchers() {
    assert_eq!(dispatcher_name("HL.Dispatcher(exec_cmd)"), "exec_cmd");
    assert_eq!(dispatcher_name("function: 0x5581"), "lua");
}

#[test]
fn reads_a_keybind() {
    let bind = keybind(raw(
        r#"{"locked": true, "repeat": false, "modmask": 65, "submap": "", "key": "Q",
            "keycode": 0, "catch_all": false, "description": "Close active window",
            "dispatcher": "HL.Dispatcher(close)", "arg": "42"}"#,
    ))
    .unwrap();
    assert_eq!(bind.held, vec![Held::Super, Held::Shift]);
    assert_eq!(bind.key, "Q");
    assert_eq!(bind.name.as_deref(), Some("Close active window"));
    assert_eq!(bind.group.as_deref(), Some("Windows"));
    assert_eq!(bind.run, "42");
    assert!(bind.locked);
    assert_eq!(bind.submap, None);
}

#[test]
fn names_a_key_given_by_its_code() {
    let bind = keybind(raw(
        r#"{"modmask": 8, "key": "", "keycode": 49, "dispatcher": "HL.Dispatcher(exec_cmd)", "arg": "7"}"#,
    ))
    .unwrap();
    assert_eq!(bind.key, "Grave");
    assert_eq!(bind.held, vec![Held::Alt]);
}

#[test]
fn leaves_out_catch_alls() {
    assert!(keybind(raw(r#"{"catch_all": true, "key": "", "arg": "1"}"#)).is_none());
}

#[test]
fn runs_only_a_reference() {
    assert!(super::run("1; os.exit()").is_err());
    assert!(super::run("").is_err());
}
