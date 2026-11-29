use std::{
    sync::Arc,
    time::{Duration, SystemTime},
};

use super::newest;
use crate::features::notifications::{
    history::Earlier,
    notification::{Expire, Notification},
    state::State,
};

fn arrived(app: &str, summary: &str, received: SystemTime) -> Earlier {
    Earlier {
        session: 1,
        notification: Notification {
            id: 1,
            app: app.to_owned(),
            summary: summary.to_owned(),
            body: String::new(),
            critical: false,
            icon: None,
            image: None,
            lead: None,
            transient: false,
            resident: false,
            expire: Expire::Default,
            actions: Vec::new(),
            received,
            posted: None,
        },
    }
}

fn with(history: Vec<Earlier>) -> State {
    State {
        history: Arc::new(history),
        ..State::default()
    }
}

#[test]
fn the_newest_recent_notification_is_offered() {
    let now = SystemTime::UNIX_EPOCH + Duration::from_secs(10_000);
    let state = with(vec![
        arrived("GitHub", "Build failed", now - Duration::from_secs(60)),
        arrived("Mail", "Older", now - Duration::from_secs(120)),
    ]);
    let offered = newest(&state, now, |_| false).unwrap();
    assert_eq!(offered.from, "Notification · GitHub");
    assert_eq!(offered.question, "What does this mean: “Build failed”");
}

#[test]
fn old_private_or_empty_ones_are_not() {
    let now = SystemTime::UNIX_EPOCH + Duration::from_secs(10_000);
    let old = with(vec![arrived(
        "GitHub",
        "Build failed",
        now - Duration::from_secs(3_600),
    )]);
    assert!(newest(&old, now, |_| false).is_none());
    let empty = with(vec![arrived("GitHub", " ", now)]);
    assert!(newest(&empty, now, |_| false).is_none());
    let private = State {
        private: true,
        ..with(vec![arrived("GitHub", "Build failed", now)])
    };
    assert!(newest(&private, now, |_| false).is_none());
}

#[test]
fn a_private_app_is_not_offered() {
    let now = SystemTime::UNIX_EPOCH + Duration::from_secs(10_000);
    let state = with(vec![arrived("Signal", "Hi", now - Duration::from_secs(60))]);
    assert!(newest(&state, now, |notification| notification.app == "Signal").is_none());
}
