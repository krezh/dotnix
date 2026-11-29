//! The colors a calendar can take, by name, in the order they are offered. Red is left out: it
//! means something is wrong.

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
