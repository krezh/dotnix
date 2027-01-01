//! The colors something can be given by name, such as a calendar, in the order they are offered.
//! Red is left out: it means something is wrong.

use serde::{Deserialize, Deserializer};

use crate::{
    limits::read_as,
    theme::{
        BLUE, FLAMINGO, GREEN, LAVENDER, MAROON, MAUVE, PEACH, PINK, SAPPHIRE, SKY, TEAL, YELLOW,
    },
};

pub const NAMES: [&str; 12] = [
    "mauve", "sapphire", "peach", "green", "pink", "teal", "yellow", "lavender", "flamingo",
    "blue", "sky", "maroon",
];

const COLORS: [u32; 12] = [
    MAUVE, SAPPHIRE, PEACH, GREEN, PINK, TEAL, YELLOW, LAVENDER, FLAMINGO, BLUE, SKY, MAROON,
];

/// The plain hue each stands for in [`nearest`], in degrees. The pastels' own sit too close
/// together to tell orange from yellow.
const HUES: [f32; 12] = [
    275.0, 200.0, 30.0, 115.0, 315.0, 172.0, 52.0, 258.0, 14.0, 225.0, 187.0, 355.0,
];

/// What [`hashed`] picks from: none near the accent blue or the red of something wrong.
const HASHED: [u32; 6] = [MAUVE, PEACH, GREEN, PINK, TEAL, YELLOW];

/// One of [`NAMES`], as a setting holds it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Name(pub &'static str);

impl<'de> Deserialize<'de> for Name {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        read_as(deserializer, |name| {
            named(name)
                .map(Self)
                .ok_or_else(|| format!("no color {name:?}; pick one of {}", NAMES.join(", ")))
        })
    }
}

/// The name as it is written here.
pub fn named(name: &str) -> Option<&'static str> {
    let wanted = name.trim().to_ascii_lowercase();
    NAMES.into_iter().find(|name| *name == wanted)
}

pub fn color(name: &str) -> Option<u32> {
    let name = name.trim().to_ascii_lowercase();
    NAMES
        .iter()
        .position(|known| *known == name)
        .map(|index| COLORS[index])
}

/// Around the color wheel, in degrees; `None` for a gray.
fn hue(color: u32) -> Option<f32> {
    let [_, r, g, b] = color.to_be_bytes().map(|part| f32::from(part) / 255.0);
    let most = r.max(g).max(b);
    let spread = most - r.min(g).min(b);
    if spread < 0.06 {
        return None;
    }
    let sixth = if most <= r {
        (g - b) / spread
    } else if most <= g {
        (b - r) / spread + 2.0
    } else {
        (r - g) / spread + 4.0
    };
    Some((sixth * 60.0).rem_euclid(360.0))
}

/// The one that stands for any other color, by hue; `None` for a gray.
pub fn nearest(color: u32) -> Option<&'static str> {
    let wanted = hue(color)?;
    let away = |other: f32| {
        let apart = (other - wanted).rem_euclid(360.0);
        apart.min(360.0 - apart)
    };
    NAMES
        .iter()
        .zip(HUES)
        .min_by(|(_, a), (_, b)| away(*a).total_cmp(&away(*b)))
        .map(|(name, _)| *name)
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
