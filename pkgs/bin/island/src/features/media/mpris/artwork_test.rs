use std::{
    path::PathBuf,
    time::{Duration, UNIX_EPOCH},
};

use super::{fetchable, leads_here, led_on, oldest};

#[test]
fn a_redirect_is_followed_from_where_it_was() {
    let from = "https://a.org/release/1";
    assert_eq!(
        led_on(from, "/art.png").as_deref(),
        Some("https://a.org/art.png")
    );
    assert_eq!(
        led_on(from, "//b.org/x").as_deref(),
        Some("https://b.org/x")
    );
    assert_eq!(
        led_on(from, "http://c.org").as_deref(),
        Some("http://c.org")
    );
    for (to, led) in [
        ("art.png", "https://a.org/release/art.png"),
        ("./art.png?s=2", "https://a.org/release/art.png?s=2"),
        ("../art.png", "https://a.org/art.png"),
        ("../../../art.png", "https://a.org/art.png"),
        ("?size=large", "https://a.org/release/1?size=large"),
    ] {
        assert_eq!(led_on(from, to).as_deref(), Some(led));
    }
    assert_eq!(
        led_on("https://a.org", "art.png").as_deref(),
        Some("https://a.org/art.png")
    );
}

#[test]
fn a_short_way_to_write_this_machine_is_seen_through() {
    assert!(leads_here("http://127.1/art.png"));
    assert!(!leads_here("http://192.168.1.20/art.png"));
}

#[test]
fn art_comes_only_from_the_web_off_this_machine() {
    assert!(fetchable("https://i.scdn.co/image/ab67"));
    assert!(fetchable("http://192.168.1.20:8096/Items/1/Images/Primary"));
    for url in [
        "http://localhost:8080/art.png",
        "http://127.0.0.1/art.png",
        "https://user@127.0.0.2:443/art.png",
        "http://[::1]:9000/art.png",
        "http://0.0.0.0/art.png",
        "http://music.localhost/art.png",
        "http://localhost./art.png",
        "http://[::ffff:127.0.0.1]/art.png",
        "ftp://example.com/art.png",
        "httpx://example.com/art.png",
        "https:///art.png",
    ] {
        assert!(!fetchable(url), "{url}");
    }
}

#[test]
fn only_the_oldest_go() {
    let file = |seconds: u64| {
        (
            UNIX_EPOCH + Duration::from_secs(seconds),
            PathBuf::from(format!("/art/{seconds}")),
        )
    };
    let gone = oldest(vec![file(2), file(4), file(1), file(3)], 2);
    assert_eq!(gone, vec![PathBuf::from("/art/2"), PathBuf::from("/art/1")]);
}

#[test]
fn nothing_goes_under_the_limit() {
    assert!(oldest(Vec::new(), 2).is_empty());
}
