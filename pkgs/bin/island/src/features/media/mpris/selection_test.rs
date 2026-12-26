use super::{Following, Track};
use std::sync::mpsc;

#[test]
fn a_pick_survives_refresh_until_another_player_starts() {
    let mut following = Following::default();
    let mut tracks = [
        Track::sample("a", "One", true, None),
        Track::sample("b", "Two", false, None),
    ];
    assert_eq!(following.choose(&tracks), Some(0));
    following.picked = Some("b".into());
    assert_eq!(following.choose(&tracks), Some(1));
    tracks[0].playing = false;
    assert_eq!(following.choose(&tracks), Some(1));
    tracks[0].playing = true;
    assert_eq!(following.choose(&tracks), Some(0));
}

#[test]
fn a_stopped_player_keeps_its_last_title_only_until_it_disappears() {
    let mut following = Following::default();
    let (changed, _receiver) = mpsc::channel();
    following.select(vec![Track::sample("a", "One", true, None)], &changed);
    let mut stopped = Track::sample("a", "", false, None);
    stopped.stopped = true;
    let players = following.select(vec![stopped.clone()], &changed);
    assert_eq!(players.all[0].title, "One");
    assert!(players.current().is_none());
    following.select(Vec::new(), &changed);
    assert!(following.select(vec![stopped], &changed).all.is_empty());
}
