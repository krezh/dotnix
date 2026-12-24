//! The colors a country's holidays can take: the palette's, and red, which here means a day off
//! as it does on a paper calendar.

use crate::{palette, theme::RED};

pub const NAMES: [&str; 13] = [
    "peach", "red", "sapphire", "green", "pink", "teal", "yellow", "mauve", "lavender", "flamingo",
    "blue", "sky", "maroon",
];

const OWN: &str = "red";

pub fn color(name: &str) -> Option<u32> {
    if name.trim().eq_ignore_ascii_case(OWN) {
        return Some(RED);
    }
    palette::color(name)
}

pub fn named(name: &str) -> Option<&'static str> {
    let wanted = name.trim().to_ascii_lowercase();
    NAMES.into_iter().find(|name| *name == wanted)
}

/// Those a country takes when none is chosen: never red, which is only ever picked.
pub fn given() -> impl Iterator<Item = &'static str> {
    NAMES.into_iter().filter(|name| *name != OWN)
}

/// The one the `index`-th country takes when none is chosen.
pub fn nth(index: usize) -> &'static str {
    given().nth(index % (NAMES.len() - 1)).unwrap_or(NAMES[0])
}

#[cfg(test)]
#[path = "colors_test.rs"]
mod tests;
