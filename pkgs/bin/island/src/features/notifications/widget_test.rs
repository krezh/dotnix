use super::super::notification::{Expire, Notification};
use super::{State, apps, tip};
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
    let rows = apps(&state);
    assert_eq!(rows.len(), 1);
    assert_eq!((rows[0].label(), rows[0].value()), ("Mail", "2 missed"));
    for (private, locked) in [(true, false), (false, true)] {
        state.private = private;
        state.locked = locked;
        let tooltip = tip(&state, None);
        assert!(tooltip.groups()[0].rows().is_empty());
        assert_eq!(tooltip.groups()[0].pills()[0].text, "2 missed");
    }
}
