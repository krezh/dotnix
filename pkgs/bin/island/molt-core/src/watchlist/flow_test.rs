use super::*;

#[test]
fn a_refresh_that_failed_says_so() {
    let mut screen = Watchlist {
        prs: Vec::new(),
        query: String::new(),
        selected: None,
        track: String::new(),
        tracking: false,
        track_wrong: false,
        refreshing: true,
        status: None,
    };
    let errors = ["no network".to_owned(), "no network".to_owned()];
    screen.update(Msg::Refreshed(Vec::new(), failed(&errors, 5)));
    assert_eq!(
        screen.status,
        Some(("Cannot refresh 2 of 5: no network".to_owned(), true))
    );
    screen.refreshing = true;
    screen.update(Msg::Refreshed(Vec::new(), failed(&[], 5)));
    assert_eq!(screen.status, None);
}

#[test]
fn what_cannot_be_tracked_is_wrong_until_it_is_typed_in() {
    let mut screen = Watchlist {
        prs: Vec::new(),
        query: String::new(),
        selected: None,
        track: String::new(),
        tracking: false,
        track_wrong: false,
        refreshing: false,
        status: None,
    };
    screen.update(Msg::TrackText("nonsense".to_owned()));
    assert_eq!(screen.update(Msg::Track), None);
    assert!(screen.track_wrong);
    screen.update(Msg::TrackText("#1".to_owned()));
    assert!(!screen.track_wrong);
    assert!(screen.status.is_some(), "why stays until it is tried again");
    screen.tracking = true;
    screen.update(Msg::Tracked(Err("no such pull request".to_owned())));
    assert!(screen.track_wrong);
}
