//! What a feature knows of what you are doing right now, which the AI chat can offer to ask about.

/// Something going on, such as the song playing, for the AI chat to offer a question about.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Suggestion {
    /// The app it is about, such as the player or the app that sent a notification, so one the
    /// user keeps out of suggestions is left out.
    pub app: String,
    /// The lending feature's own glyph, by its key.
    pub glyph: &'static str,
    pub tint: u32,
    /// Where it comes from, said first and fainter, such as `Playing · Moderat, Bad Kingdom`.
    pub from: String,
    /// What it is, for Claude to word a question from, such as `the song “Bad Kingdom” by Moderat`.
    pub about: String,
    /// Asked as it is when no better wording comes.
    pub question: String,
}
