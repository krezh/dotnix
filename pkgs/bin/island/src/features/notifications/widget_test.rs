use super::super::notification::{Expire, Notification};
use super::{State, Tooltip, missed_tip};
#[test]
fn group_by_app_only_when_visible() {
    let note = Notification {
        id: 1,
        app: "Mail".into(),
        summary: "Secret".into(),
        body: String::new(),
        critical: false,
        icon: None,
        image: None,
        lead: None,
        transient: false,
        resident: false,
        expire: Expire::Default,
        actions: Vec::new(),
        received: std::time::SystemTime::now(),
        posted: None,
    };
    let mut state = State {
        missed: std::sync::Arc::new(vec![note; 2]),
        ..State::default()
    };
    let Tooltip::Details { rows, .. } = missed_tip(&state, "Two".into()) else {
        panic!()
    };
    assert_eq!(rows.len(), 1);
    assert_eq!(&*rows[0].time, "2");
    assert_eq!(&*rows[0].title, "Mail");
    for (private, locked) in [(true, false), (false, true)] {
        state.private = private;
        state.locked = locked;
        assert_eq!(missed_tip(&state, "Two".into()), Tooltip::text("Two"));
    }
}
