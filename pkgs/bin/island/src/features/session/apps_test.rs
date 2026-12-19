use std::collections::{HashMap, HashSet};

use super::{Source, accept_opened, confirmed, open_for_test, should_term, still_open};
use crate::{
    features::session::process::{self, Identity, Process},
    wm::{Client, Layer},
};

fn identity(started: u64) -> Identity {
    Identity { pid: 1234, started }
}

fn client(address: &str) -> Client {
    Client {
        address: address.to_owned(),
        class: "Editor".to_owned(),
        title: "Unsaved".to_owned(),
        pid: 1234,
    }
}

#[test]
fn open_until_both_its_process_and_its_window_are_gone() {
    let app = open_for_test("0xabcd", 1234, true, Some(identity(10)));
    assert!(still_open(&app, &[], &HashSet::from([identity(10)])));
    assert!(still_open(&app, &[client("0xabcd")], &HashSet::new()));
    assert!(!still_open(&app, &[], &HashSet::new()));
}

#[test]
fn a_reused_number_does_not_keep_the_old_process_open() {
    let app = open_for_test("0xabcd", 1234, true, Some(identity(10)));
    assert!(!still_open(&app, &[], &HashSet::from([identity(11)])));
}

#[test]
fn a_process_with_a_window_is_asked_through_the_window() {
    let living = HashSet::from([identity(10)]);
    let windowed = HashSet::from([1234]);
    assert!(!should_term(
        identity(10),
        &living,
        &windowed,
        &HashSet::new(),
        true
    ));
    assert!(should_term(
        identity(10),
        &living,
        &HashSet::new(),
        &HashSet::new(),
        false
    ));
    assert!(!should_term(
        identity(10),
        &living,
        &HashSet::new(),
        &living,
        false
    ));
    assert!(should_term(
        identity(10),
        &living,
        &HashSet::new(),
        &living,
        true
    ));
}

#[test]
fn nothing_gone_or_reused_is_signalled() {
    assert!(!should_term(
        identity(10),
        &HashSet::from([identity(11)]),
        &HashSet::new(),
        &HashSet::new(),
        true
    ));
}

#[test]
fn confirmation_drops_stale_clients_layers_and_reused_children() {
    let client_app = open_for_test("0xabcd", 1234, true, Some(identity(10)));
    assert!(confirmed(
        &client_app,
        Source::Client(None),
        &[client("0xabcd")],
        &[]
    ));
    assert!(confirmed(
        &client_app,
        Source::Client(Some(identity(10))),
        &[client("0xabcd")],
        &[]
    ));
    assert!(!confirmed(
        &client_app,
        Source::Client(Some(identity(11))),
        &[client("0xabcd")],
        &[]
    ));
    let unpinned_client = open_for_test("0xabcd", 1234, true, None);
    assert!(confirmed(
        &unpinned_client,
        Source::Client(Some(identity(11))),
        &[client("0xabcd")],
        &[]
    ));
    assert!(!confirmed(&client_app, Source::Client(None), &[], &[]));
    assert!(!confirmed(
        &client_app,
        Source::Client(None),
        &[Client {
            pid: 9999,
            ..client("0xabcd")
        }],
        &[]
    ));

    let layer_app = open_for_test("pid-1234", 1234, false, Some(identity(10)));
    let matching_layer = Layer {
        namespace: "Editor".to_owned(),
        pid: 1234,
    };
    assert!(confirmed(
        &layer_app,
        Source::Layer(None),
        &[],
        std::slice::from_ref(&matching_layer)
    ));
    assert!(confirmed(
        &layer_app,
        Source::Layer(Some(identity(10))),
        &[],
        std::slice::from_ref(&matching_layer)
    ));
    assert!(!confirmed(
        &layer_app,
        Source::Layer(Some(identity(11))),
        &[],
        std::slice::from_ref(&matching_layer)
    ));
    assert!(!confirmed(&layer_app, Source::Layer(None), &[], &[]));
    assert!(!confirmed(
        &layer_app,
        Source::Layer(None),
        &[],
        &[Layer {
            namespace: "Other".to_owned(),
            pid: 1234,
        }]
    ));
    assert!(!confirmed(
        &layer_app,
        Source::Layer(None),
        &[],
        &[Layer {
            namespace: "Editor".to_owned(),
            pid: 9999,
        }]
    ));
    let dead_layer = open_for_test("pid-1234", 1234, false, None);
    assert!(!confirmed(
        &dead_layer,
        Source::Layer(None),
        &[],
        std::slice::from_ref(&matching_layer)
    ));
    assert!(!confirmed(
        &dead_layer,
        Source::Layer(Some(identity(10))),
        &[],
        std::slice::from_ref(&matching_layer)
    ));

    let child_app = open_for_test("pid-1234", 1234, false, Some(identity(10)));
    assert!(confirmed(&child_app, Source::Child(identity(10)), &[], &[]));
    assert!(!confirmed(
        &child_app,
        Source::Child(identity(11)),
        &[],
        &[]
    ));
    let gone_child = open_for_test("pid-1234", 1234, false, None);
    assert!(!confirmed(
        &gone_child,
        Source::Child(identity(10)),
        &[],
        &[]
    ));
}

#[test]
fn accept_opened_excludes_verified_xwayland_and_keeps_other_processes() {
    let me = process::stat(std::process::id() as i32).unwrap().unwrap();
    let (opened, _) = Process::open_for(me.identity.pid, Some(me.identity))
        .unwrap()
        .unwrap();
    let mut kept = HashSet::new();
    let mut processes = HashMap::new();
    assert_eq!(
        accept_opened(
            me.identity.pid,
            Some((opened, "Xwayland".to_owned())),
            &mut kept,
            &mut processes,
        ),
        None
    );
    assert!(kept.contains(&me.identity.pid));
    assert!(processes.is_empty());

    let (opened, name) = Process::open_for(me.identity.pid, Some(me.identity))
        .unwrap()
        .unwrap();
    let mut kept = HashSet::new();
    let mut processes = HashMap::new();
    assert_eq!(
        accept_opened(
            me.identity.pid,
            Some((opened, name)),
            &mut kept,
            &mut processes
        ),
        Some(me.identity)
    );
    assert!(!kept.contains(&me.identity.pid));
    assert!(processes.contains_key(&me.identity));
}
