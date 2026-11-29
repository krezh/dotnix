use std::collections::HashMap;

use super::{Owner, claim_from};

fn app(name: &str) -> Owner {
    Owner::App(name.to_owned())
}

#[test]
fn a_fixed_id_keeps_replacing() {
    let mut owners = HashMap::new();
    let unused = || -> u32 { panic!("no fresh id is needed") };
    assert_eq!(claim_from(&mut owners, 2593, app("volume"), unused), 2593);
    assert_eq!(claim_from(&mut owners, 2593, app("volume"), unused), 2593);
}

#[test]
fn another_apps_id_is_not_taken() {
    let mut owners = HashMap::from([(5, app("mail"))]);
    assert_eq!(claim_from(&mut owners, 5, app("chat"), || 6), 6);
    assert_eq!(owners[&5], app("mail"));
    assert_eq!(owners[&6], app("chat"));
}

#[test]
fn an_app_named_island_cannot_take_islands_own() {
    let mut owners = HashMap::from([(5, Owner::Island)]);
    assert_eq!(claim_from(&mut owners, 5, app("island"), || 6), 6);
    assert_eq!(owners[&5], Owner::Island);
}

#[test]
fn fresh_ids_skip_what_is_held() {
    let mut owners = HashMap::from([(1, app("mail")), (2, app("chat"))]);
    let mut next = 0;
    let fresh = || {
        next += 1;
        next
    };
    assert_eq!(claim_from(&mut owners, 0, app("new"), fresh), 3);
}
