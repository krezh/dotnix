//! The colors something can be given by name, such as a calendar, in the order they are offered.
//! Red is left out: it means something is wrong.

use crate::theme::{
    BLUE, FLAMINGO, GREEN, LAVENDER, MAROON, MAUVE, PEACH, PINK, SAPPHIRE, SKY, TEAL, YELLOW,
};

pub const NAMES: [&str; 12] = [
    "mauve", "sapphire", "peach", "green", "pink", "teal", "yellow", "lavender", "flamingo",
    "blue", "sky", "maroon",
];

const COLORS: [u32; 12] = [
    MAUVE, SAPPHIRE, PEACH, GREEN, PINK, TEAL, YELLOW, LAVENDER, FLAMINGO, BLUE, SKY, MAROON,
];

/// What [`hashed`] picks from: none near the accent blue or the red of something wrong.
const HASHED: [u32; 6] = [MAUVE, PEACH, GREEN, PINK, TEAL, YELLOW];

pub fn color(name: &str) -> Option<u32> {
    let name = name.trim().to_ascii_lowercase();
    NAMES
        .iter()
        .position(|known| *known == name)
        .map(|index| COLORS[index])
}

/// The one the `index`-th calendar takes when none is chosen.
pub fn nth(index: usize) -> &'static str {
    NAMES[index % NAMES.len()]
}

/// The one `key` always takes when none is chosen; two keys can take the same.
pub fn hashed(key: &str) -> u32 {
    let hash = key.bytes().fold(0u32, |hash, byte| {
        hash.wrapping_mul(31).wrapping_add(byte.into())
    });
    HASHED[hash as usize % HASHED.len()]
}
