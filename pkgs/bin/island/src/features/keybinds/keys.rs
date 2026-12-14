//! A keybind's keys as caps to draw, named as people read them rather than as a config spells
//! them.

use crate::{units::capitalise, wm::Held};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Cap {
    Held(&'static str),
    Key(String),
    /// A glyph's key and what the key is, for its tip.
    Glyph(&'static str, &'static str),
    /// A glyph's key before words.
    Labelled(&'static str, &'static str),
    Through,
}

pub(super) fn held(held: Held) -> Cap {
    Cap::Held(match held {
        Held::Super => "Super",
        Held::Ctrl => "Ctrl",
        Held::Alt => "Alt",
        Held::Shift => "Shift",
    })
}

/// Which of a family a key belongs to, if any.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Kind {
    /// 1 to 9 then 0, in keyboard order.
    Digit(u8),
    /// Left, up, down, right.
    Arrow(u8),
    /// Up, then down.
    Wheel(u8),
}

impl Kind {
    /// Where it is in its family.
    pub(super) fn place(self) -> u8 {
        match self {
            Self::Digit(place) | Self::Arrow(place) | Self::Wheel(place) => place,
        }
    }
}

pub(super) fn kind(key: &str) -> Option<Kind> {
    let lower = key.to_ascii_lowercase();
    if let [digit @ b'0'..=b'9'] = lower.as_bytes() {
        let place = if *digit == b'0' { 9 } else { digit - b'1' };
        return Some(Kind::Digit(place));
    }
    match lower.as_str() {
        "left" => Some(Kind::Arrow(0)),
        "up" => Some(Kind::Arrow(1)),
        "down" => Some(Kind::Arrow(2)),
        "right" => Some(Kind::Arrow(3)),
        "wheelup" | "mouse_up" | "wheel_up" => Some(Kind::Wheel(0)),
        "wheeldown" | "mouse_down" | "wheel_down" => Some(Kind::Wheel(1)),
        _ => None,
    }
}

pub(super) fn cap(key: &str) -> Cap {
    let lower = key.to_ascii_lowercase();
    let word = |word: &str| Cap::Key(word.to_owned());
    match lower.as_str() {
        "return" | "enter" | "kp_enter" => word("Enter"),
        "escape" | "esc" => word("Esc"),
        "grave" | "code:49" => word("`"),
        "left" => word("←"),
        "right" => word("→"),
        "up" => word("↑"),
        "down" => word("↓"),
        "minus" => word("−"),
        "equal" | "plus" => word("="),
        "bracketleft" => word("["),
        "bracketright" => word("]"),
        "comma" => word(","),
        "period" => word("."),
        "slash" => word("/"),
        "backslash" => word("\\"),
        "semicolon" => word(";"),
        "apostrophe" => word("'"),
        "space" => word("Space"),
        "tab" => word("Tab"),
        "backspace" => word("Backspace"),
        "delete" => word("Del"),
        "insert" => word("Ins"),
        "print" => word("Print"),
        "home" => word("Home"),
        "end" => word("End"),
        "page_up" | "prior" | "pageup" => word("PgUp"),
        "page_down" | "next" | "pagedown" => word("PgDn"),
        "xf86audioraisevolume" => Cap::Glyph("key-volume-up", "Volume up"),
        "xf86audiolowervolume" => Cap::Glyph("key-volume-down", "Volume down"),
        "xf86audiomute" => Cap::Glyph("key-mute", "Mute"),
        "xf86audioplay" | "xf86audiopause" => Cap::Glyph("key-play", "Play"),
        "xf86audioprev" => Cap::Glyph("key-previous", "Previous"),
        "xf86audionext" => Cap::Glyph("key-next", "Next"),
        "xf86monbrightnessup" => Cap::Glyph("key-brighter", "Brightness up"),
        "xf86monbrightnessdown" => Cap::Glyph("key-dimmer", "Brightness down"),
        "wheelup" | "mouse_up" | "wheel_up" => Cap::Labelled("key-mouse", "Scroll ↑"),
        "wheeldown" | "mouse_down" | "wheel_down" => Cap::Labelled("key-mouse", "Scroll ↓"),
        "mouse:272" | "btnleft" => Cap::Labelled("key-mouse", "Left"),
        "mouse:273" | "btnright" => Cap::Labelled("key-mouse", "Right"),
        "mouse:274" | "btnmiddle" => Cap::Labelled("key-mouse", "Middle"),
        _ if key.chars().count() == 1 => Cap::Key(key.to_uppercase()),
        _ => Cap::Key(capitalise(key.strip_prefix("XF86").unwrap_or(key))),
    }
}

/// The caps of a family's keys, in order, after what they hold: the digits from the first to the
/// last, the arrows as one cap, the wheel as one.
pub(super) fn family_caps(kinds: &[Kind]) -> Vec<Cap> {
    let digit = |kind: Kind| Cap::Key(((kind.place() + 1) % 10).to_string());
    match kinds {
        [first @ Kind::Digit(_), .., last] => vec![digit(*first), Cap::Through, digit(*last)],
        [Kind::Arrow(_), ..] => {
            let arrow = |kind: &Kind| ['←', '↑', '↓', '→'][usize::from(kind.place())];
            vec![Cap::Key(kinds.iter().map(arrow).collect())]
        }
        [Kind::Wheel(_), ..] => vec![Cap::Labelled("key-mouse", "Scroll")],
        _ => Vec::new(),
    }
}

/// How the keys read when typed into the search: `super shift q`.
pub(super) fn words(caps: &[Cap], raw: &[String]) -> String {
    let mut words: Vec<String> = caps
        .iter()
        .filter_map(|cap| match cap {
            Cap::Held(word) => Some((*word).to_owned()),
            Cap::Key(word) => Some(word.clone()),
            Cap::Glyph(_, tip) => Some((*tip).to_owned()),
            Cap::Labelled(_, word) => Some((*word).to_owned()),
            Cap::Through => None,
        })
        .collect();
    words.extend(raw.iter().cloned());
    words.join(" ").to_lowercase()
}
