use std::path::PathBuf;

use super::context::Kind;
use crate::features::ai::settings::Chat;
use crate::{
    glyphs,
    theme::{GREEN, MAUVE, SKY, TEAL, app_color},
};

/// How a starter is marked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Glyph {
    /// One of the chat's own, by its key.
    Key(&'static str),
    Path(PathBuf),
    None,
}

/// A way to start, filling the field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Starter {
    pub label: String,
    pub glyph: Glyph,
    pub tint: u32,
    pub fill: String,
}

struct Builtin {
    label: &'static str,
    glyph: &'static str,
    tint: u32,
    /// The apps it fits, so it comes first while one is focused.
    fits: &'static [Kind],
    /// One shows at a time, a different one each time the chat opens.
    examples: &'static [&'static str],
}

const BUILTIN: [Builtin; 4] = [
    Builtin {
        label: "Explain a command",
        glyph: "ai-command",
        tint: GREEN,
        fits: &[Kind::Terminal],
        examples: &[
            "What does tar -xzvf archive.tgz -C /tmp do?",
            "What does find . -mtime -1 -type f print?",
            "Explain: rsync -avh --delete src/ dst/",
            "What does set -euo pipefail change in a script?",
        ],
    },
    Builtin {
        label: "Write a jq filter",
        glyph: "ai-jq",
        tint: MAUVE,
        fits: &[Kind::Terminal, Kind::Editor],
        examples: &[
            "Write a jq filter that sums .size over all files",
            "Write a jq filter that groups items by .type and counts them",
            "Write a jq filter that keeps entries whose .tags has \"nix\"",
        ],
    },
    Builtin {
        label: "Ask about Nix",
        glyph: "ai-nix",
        tint: SKY,
        fits: &[Kind::Editor, Kind::Terminal],
        examples: &[
            "In Nix, how do I pin one input of a flake?",
            "In Nix, how do I override a package's version?",
            "In Nix, what is the difference between mkIf and optionals?",
        ],
    },
    Builtin {
        label: "Look something up",
        glyph: "ai-web",
        tint: TEAL,
        fits: &[Kind::Browser],
        examples: &[
            "Look up what changed in the latest Hyprland release",
            "Look up whether wgpu can import dma-bufs yet",
            "Look up the current Rust edition and what it changed",
        ],
    },
];

/// The starters to show while `class`, of `kind`, is focused: the built-in ones, then yours,
/// the ones fitting it first. Yours for certain apps show only while one of them is focused.
/// Each built-in one shows its example for the `opens`th time the chat opened.
pub fn shown(chat: &Chat, focused: Option<(&str, Kind)>, opens: usize) -> Vec<Starter> {
    let builtin = BUILTIN
        .iter()
        .filter(|_| chat.builtin_starters)
        .map(|starter| {
            let fits = focused.is_some_and(|(_, kind)| starter.fits.contains(&kind));
            let example = starter.examples[opens % starter.examples.len()];
            (
                fits,
                Starter {
                    label: starter.label.to_owned(),
                    glyph: Glyph::Key(starter.glyph),
                    tint: starter.tint,
                    fill: example.to_owned(),
                },
            )
        });
    let own = chat.starters.iter().filter_map(|starter| {
        let fits = focused.is_some_and(|(class, _)| {
            starter
                .apps
                .iter()
                .any(|app| app.trim().eq_ignore_ascii_case(class))
        });
        if !starter.apps.is_empty() && !fits {
            return None;
        }
        let glyph = starter
            .glyph
            .as_deref()
            .and_then(glyphs::bundled)
            .map_or(Glyph::None, Glyph::Path);
        Some((
            fits,
            Starter {
                label: starter.label.trim().to_owned(),
                glyph,
                tint: app_color(&starter.label),
                fill: starter.fill.clone(),
            },
        ))
    });
    let mut all: Vec<(bool, Starter)> = builtin.chain(own).collect();
    all.sort_by_key(|(fits, _)| !fits);
    all.into_iter().map(|(_, starter)| starter).collect()
}

#[cfg(test)]
#[path = "starters_test.rs"]
mod tests;
