pub const CRUST: u32 = 0x11111b;
pub const BASE: u32 = 0x1e1e2e;
pub const SURFACE1: u32 = 0x45475a;
pub const SURFACE2: u32 = 0x585b70;
pub const OVERLAY0: u32 = 0x6c7086;
pub const OVERLAY1: u32 = 0x7f849c;
pub const OVERLAY2: u32 = 0x9399b2;
pub const SUBTEXT0: u32 = 0xa6adc8;
pub const SUBTEXT1: u32 = 0xbac2de;
pub const TEXT: u32 = 0xcdd6f4;
pub const LAVENDER: u32 = 0xb4befe;
pub const BLUE: u32 = 0x89b4fa;
pub const SAPPHIRE: u32 = 0x74c7ec;
pub const SKY: u32 = 0x89dceb;
pub const TEAL: u32 = 0x94e2d5;
pub const GREEN: u32 = 0xa6e3a1;
pub const YELLOW: u32 = 0xf9e2af;
pub const PEACH: u32 = 0xfab387;
pub const MAROON: u32 = 0xeba0ac;
pub const RED: u32 = 0xf38ba8;
pub const MAUVE: u32 = 0xcba6f7;
pub const PINK: u32 = 0xf5c2e7;
pub const FLAMINGO: u32 = 0xf2cdcd;

pub const ACCENT: u32 = BLUE;
pub const ON_ACCENT: u32 = CRUST;
pub const CRITICAL: u32 = RED;

pub fn app_color(app: &str) -> u32 {
    const COLORS: [u32; 12] = [
        BLUE, MAUVE, PEACH, GREEN, TEAL, PINK, SKY, YELLOW, LAVENDER, SAPPHIRE, MAROON, FLAMINGO,
    ];
    let hash = app.bytes().fold(0u32, |hash, byte| {
        hash.wrapping_mul(31).wrapping_add(byte.into())
    });
    COLORS[hash as usize % COLORS.len()]
}

/// The palette's colors a picture's own color can be matched to.
const ACCENTS: [u32; 12] = [
    RED, MAROON, PEACH, YELLOW, GREEN, TEAL, SKY, SAPPHIRE, BLUE, LAVENDER, MAUVE, PINK,
];

/// Hue in degrees, saturation and value, each of `rgb`.
pub fn hsv(rgb: u32) -> (f32, f32, f32) {
    let [r, g, b] = [16, 8, 0].map(|shift| ((rgb >> shift) & 0xff) as f32 / 255.0);
    let high = r.max(g).max(b);
    let low = r.min(g).min(b);
    let range = high - low;
    let hue = if range == 0.0 {
        0.0
    } else if high == r {
        60.0 * ((g - b) / range).rem_euclid(6.0)
    } else if high == g {
        60.0 * ((b - r) / range + 2.0)
    } else {
        60.0 * ((r - g) / range + 4.0)
    };
    let saturation = if high == 0.0 { 0.0 } else { range / high };
    (hue, saturation, high)
}

/// The palette's color nearest in hue to `rgb`.
pub fn nearest_accent(rgb: u32) -> u32 {
    let (hue, _, _) = hsv(rgb);
    let apart = |accent: &u32| {
        let distance = (hsv(*accent).0 - hue).abs();
        distance.min(360.0 - distance)
    };
    ACCENTS
        .into_iter()
        .min_by(|a, b| apart(a).total_cmp(&apart(b)))
        .unwrap_or(ACCENT)
}

fn linear(channel: u32) -> f32 {
    let channel = channel as f32 / 255.0;
    if channel <= 0.04045 {
        channel / 12.92
    } else {
        ((channel + 0.055) / 1.055).powf(2.4)
    }
}

fn gamma(channel: f32) -> u32 {
    let channel = if channel <= 0.003_130_8 {
        12.92 * channel
    } else {
        1.055 * channel.powf(1.0 / 2.4) - 0.055
    };
    (channel.clamp(0.0, 1.0) * 255.0).round() as u32
}

/// `rgb` as lightness, chroma and hue in degrees, the space a color eases through so it keeps its
/// strength on the way, rather than passing through grey.
pub fn oklch(rgb: u32) -> [f32; 3] {
    let [r, g, b] = [16, 8, 0].map(|shift| linear((rgb >> shift) & 0xff));
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    let lightness = 0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s;
    let a = 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s;
    let b = 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s;
    [lightness, a.hypot(b), b.atan2(a).to_degrees()]
}

/// The color at `oklch`, back in red, green and blue.
pub fn from_oklch([lightness, chroma, hue]: [f32; 3]) -> u32 {
    let (a, b) = (
        chroma * hue.to_radians().cos(),
        chroma * hue.to_radians().sin(),
    );
    let l = (lightness + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
    let m = (lightness - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
    let s = (lightness - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
    let r = 4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s;
    let g = -1.268_438 * l + 2.609_757_4 * m - 0.341_319_38 * s;
    let b = -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s;
    gamma(r) << 16 | gamma(g) << 8 | gamma(b)
}

/// Each channel of red, green, blue and alpha `share` of the way from `from` to `to`.
pub fn mix(from: u32, to: u32, share: f32) -> u32 {
    let channel = |shift: u32| {
        let (a, b) = ((from >> shift) & 0xff, (to >> shift) & 0xff);
        (a as f32 + (b as f32 - a as f32) * share.clamp(0.0, 1.0)).round() as u32
    };
    channel(16) << 16 | channel(8) << 8 | channel(0)
}

/// `rgb` lightened, for words on glass lit in it.
pub fn lifted(rgb: u32) -> u32 {
    mix(rgb, 0xffffff, 0.3)
}

pub const DEFAULT_OPACITY: f32 = 0.60;
pub const CARD_ALPHA: u8 = 0x26;
/// A layered card's glass and edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayerCard {
    /// How strong its glass is, as a share of a card's.
    pub glass: f32,
    /// At its top and at its foot.
    pub edge: (u32, u32),
}

/// The front card of a stack, then those behind it.
const LAYER_CARDS: [LayerCard; 3] = [
    LayerCard {
        glass: 1.0,
        edge: (0x7b7f9b, 0x3b3d51),
    },
    LayerCard {
        glass: 0.5,
        edge: (0x44475c, 0x44475c),
    },
    LayerCard {
        glass: 0.3,
        edge: (0x3a3c50, 0x3a3c50),
    },
];
/// An urgent card's edge, red over the panel.
const URGENT_EDGE: (f32, f32) = (0.95, 0.4);

/// A layered card `behind` others, between two of them while it moves from one place to the next.
pub fn layer_card(behind: f32, urgent: bool) -> LayerCard {
    let last = LAYER_CARDS.len() - 1;
    let behind = behind.clamp(0.0, last as f32);
    let near = LAYER_CARDS[behind as usize];
    let far = LAYER_CARDS[(behind as usize + 1).min(last)];
    let share = behind.fract();
    let between =
        |a: (u32, u32), b: (u32, u32), share| (mix(a.0, b.0, share), mix(a.1, b.1, share));
    let edge = between(near.edge, far.edge, share);
    let red = (
        mix(BASE, CRITICAL, URGENT_EDGE.0),
        mix(BASE, CRITICAL, URGENT_EDGE.1),
    );
    LayerCard {
        glass: near.glass + (far.glass - near.glass) * share,
        edge: if urgent {
            between(red, edge, behind.min(1.0))
        } else {
            edge
        },
    }
}

/// How strong the light round a layered card's mark is, and an urgent one's.
pub const CARD_GLOW: f32 = 0.15;
pub const URGENT_GLOW: f32 = 0.2;
/// The crust under a card's glass, and the even shadow it casts.
pub const CARD_UNDER_ALPHA: u8 = 0x33;
pub const CARD_SHADOW_ALPHA: u8 = 0x66;
pub const CARD_SHADOW_SIGMA: f32 = 6.0;
pub const CARD_SHADOW_DROP: f32 = 2.0;
/// A list grown out of a control: the panel's surface under its glass, and the wider shadow it
/// casts besides a card's.
pub const SHEET_OPACITY: f32 = 0.94;
pub const SHEET_SHADOW_ALPHA: u8 = 0x4d;
pub const SHEET_SHADOW_SIGMA: f32 = 17.0;
pub const SHEET_SHADOW_DROP: f32 = 14.0;
/// The small even shadow a control at rest casts on what it sits on.
pub const RAISED_SHADOW_ALPHA: u8 = 0x59;
pub const RAISED_SHADOW_SIGMA: f32 = 2.0;
pub const RAISED_SHADOW_DROP: f32 = 1.0;
/// The crust under a control's glass, so it reads over a light wallpaper.
pub const RAISED_UNDER_ALPHA: u8 = 0x47;
pub const NOTIFICATION_ALPHA: u8 = 0x1f;
pub const CARD_BORDER_ALPHA: u8 = 0x59;
pub const CONTROL_ALPHA: u8 = 0x59;
pub const TINT: u32 = TEXT;
pub const HOVER_ALPHA: u8 = 0x26;
pub const SELECTED_ALPHA: u8 = 0x33;
pub const TRACK_ALPHA: u8 = 0x40;
pub const ACCENT_TINT_ALPHA: u8 = 0x40;
pub const SURFACE: u32 = BASE;
pub const SURFACE_BORDER_ALPHA: u8 = 0x66;
pub const POPOVER_OPACITY: f32 = 1.0;
pub const SHADOW_ALPHA: f32 = 0.2;

pub const FONT: &str = "Rubik";
/// For code and commands.
pub const MONO: &str = "Monaspace Neon NF";

pub const fn with_alpha(rgb: u32, alpha: u8) -> u32 {
    (rgb << 8) | alpha as u32
}

#[cfg(test)]
#[path = "theme_test.rs"]
mod tests;
