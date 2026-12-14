use tracing::info;
use zbus::block_on;

use super::{Event, State};
use crate::{features::Feed, session_lock, supervisor::Ended};

pub fn follow(feed: &Feed<State, Event>) -> Ended {
    let heard = |locked| {
        info!(locked, "the session lock");
        feed.send(Event::Locked(locked))
    };
    block_on(session_lock::follow(heard)).unwrap_or_else(|error| Ended::Failed(error.to_string()))
}
