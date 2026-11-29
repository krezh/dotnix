use std::{
    path::PathBuf,
    time::{Duration, UNIX_EPOCH},
};

use super::{fetchable, oldest};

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
