use super::mpris::Track;
use crate::{features::Suggestion, theme::PINK};

/// The song playing, while it plays.
pub(super) fn playing(track: &Track) -> Option<Suggestion> {
    suggestion(&track.identity, &track.title, &track.artist, track.playing)
}

fn suggestion(player: &str, title: &str, artist: &str, playing: bool) -> Option<Suggestion> {
    let title = title.trim();
    let artist = artist.trim();
    if !playing || title.is_empty() {
        return None;
    }
    let by = if artist.is_empty() {
        String::new()
    } else {
        format!(" by {artist}")
    };
    let from = if artist.is_empty() {
        format!("Playing · {title}")
    } else {
        format!("Playing · {artist}, {title}")
    };
    Some(Suggestion {
        app: player.trim().to_owned(),
        glyph: "tab-media",
        tint: PINK,
        from,
        about: format!("the song or track “{title}”{by}, playing now"),
        question: format!("Tell me about “{title}”{by}"),
    })
}

#[cfg(test)]
#[path = "suggest_test.rs"]
mod tests;
