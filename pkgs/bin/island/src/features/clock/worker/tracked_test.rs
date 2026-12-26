use super::{Duration, Instant, Link, QUIET, Setting, Tracked};

fn calendar() -> Tracked {
    Tracked::new(
        "one".into(),
        "One".into(),
        Link::Url("https://example.org/one".into()),
        None,
        Setting::free("blue"),
        Setting::free(true),
        Duration::from_secs(600),
    )
}

#[test]
fn moving_a_calendar_invalidates_the_pending_read_and_cache_validators() {
    let mut feed = calendar();
    feed.fetching = true;
    feed.etag = Some("old".into());
    feed.modified = Some("yesterday".into());
    let generation = feed.generation;
    feed.move_to(Link::Url("https://example.org/two".into()), None);
    assert_ne!(feed.generation, generation);
    assert!(!feed.fetching);
    assert!(feed.etag.is_none() && feed.modified.is_none());
}

#[test]
fn a_change_during_a_read_schedules_another_read_after_the_quiet_period() {
    let mut feed = calendar();
    let now = Instant::now();
    feed.touched = true;
    feed.succeeded(now);
    assert_eq!(feed.next, now + QUIET);
    feed.touched = false;
    feed.succeeded(now);
    assert_eq!(feed.next, now + feed.every);
}

#[test]
fn a_feed_hint_cannot_shorten_the_interval_or_override_an_explicit_choice() {
    let mut feed = calendar();
    feed.hinted = true;
    feed.meta.every = Some(Duration::from_secs(10));
    assert_eq!(feed.interval(), feed.every);
    feed.meta.every = Some(Duration::from_secs(3600));
    assert_eq!(feed.interval(), Duration::from_secs(3600));
    feed.hinted = false;
    assert_eq!(feed.interval(), feed.every);
}

#[test]
fn reload_keeps_validators_only_for_the_same_source() {
    let mut old = calendar();
    old.synced = Some(100);
    old.etag = Some("etag".into());
    let mut same = calendar();
    same.follow_on(&old);
    assert_eq!(same.etag, old.etag);
    let mut changed = calendar();
    changed.link = Link::Url("https://example.org/other".into());
    changed.etag = old.etag.clone();
    changed.follow_on(&old);
    assert!(changed.etag.is_none());
    assert_ne!(changed.generation, old.generation);
}
