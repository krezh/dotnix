//! What in island itself keeps the screen awake, as caffeine does, told to the idle feature
//! whether it runs yet or not.

use std::{
    collections::BTreeMap,
    sync::{Mutex, mpsc::Sender},
};

use super::{
    plan::Heard,
    state::{Awake, By},
};

#[derive(Default)]
struct Held {
    /// Who, and why.
    by: BTreeMap<String, String>,
    heard: Option<Sender<Heard>>,
}

static HELD: Mutex<Held> = Mutex::new(Held {
    by: BTreeMap::new(),
    heard: None,
});

fn tell(held: &Held) {
    if let Some(heard) = &held.heard {
        let awake = held
            .by
            .iter()
            .map(|(who, why)| Awake {
                who: who.clone(),
                why: why.clone(),
                by: By::Island,
            })
            .collect();
        let _ = heard.send(Heard::Island(awake));
    }
}

/// Keeps the screen awake for `who` while `on`, or lets go.
pub fn hold(who: &str, why: &str, on: bool) {
    let mut held = HELD
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let changed = if on {
        held.by.insert(who.to_owned(), why.to_owned()).as_deref() != Some(why)
    } else {
        held.by.remove(who).is_some()
    };
    if changed {
        tell(&held);
    }
}

/// Where to tell of every change from now on, starting with what is held already.
pub fn listen(heard: Sender<Heard>) {
    let mut held = HELD
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    held.heard = Some(heard);
    tell(&held);
}
