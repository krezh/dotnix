use super::suggestion;

#[test]
fn a_playing_song_is_offered_with_its_artist() {
    let offered = suggestion("Spotify", "Bad Kingdom", "Moderat", true).unwrap();
    assert_eq!(offered.app, "Spotify");
    assert_eq!(offered.from, "Playing · Moderat, Bad Kingdom");
    assert_eq!(offered.question, "Tell me about “Bad Kingdom” by Moderat");
}

#[test]
fn paused_or_untitled_is_not() {
    assert!(suggestion("Spotify", "Bad Kingdom", "Moderat", false).is_none());
    assert!(suggestion("Spotify", " ", "Moderat", true).is_none());
    let alone = suggestion("mpv", "clip.mkv", "", true).unwrap();
    assert_eq!(alone.from, "Playing · clip.mkv");
}
