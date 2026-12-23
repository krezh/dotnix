//! Everything that flies between the bar and the lock: what it is, where it rests in each, and how
//! it gets there.

use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use super::{
    clock::{CLOCK, DATE},
    ground::Ground,
    hang::{self, APPEARS, Hung, Ways},
};
use crate::{
    glyphs::bundled,
    portrait::{Ink, Piece, Portrait},
    spring::{Spring, SpringConfig},
    stage::{CONTENT_IN, CONTENT_OUT},
    theme::{SUBTEXT0, TEXT},
};

/// How the glass pours, and what flies with it.
pub const POUR: SpringConfig = SpringConfig::new(105.0, 20.5, 1.0);
/// The clock starts down before it grows.
const GROWS_AFTER: Duration = Duration::from_millis(90);
/// What the bar does not show comes in once the glass is on its way.
pub const COMES_AFTER: Duration = Duration::from_millis(220);
/// An icon's size on a screen 900 tall.
pub const ICON: f32 = 24.0;
const WHITE: u32 = 0x00ff_ffff;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Art,
    Title,
    Artist,
    Previous,
    Play,
    Next,
    Network,
    Bluetooth,
    Audio,
    Bell,
    Missed,
    Suspend,
    Restart,
    Power,
    Clock,
    Date,
}

/// In the order they are drawn.
pub const ITEMS: [Item; 16] = [
    Item::Art,
    Item::Title,
    Item::Artist,
    Item::Previous,
    Item::Play,
    Item::Next,
    Item::Network,
    Item::Bluetooth,
    Item::Audio,
    Item::Bell,
    Item::Missed,
    Item::Suspend,
    Item::Restart,
    Item::Power,
    Item::Clock,
    Item::Date,
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub at: (f32, f32),
    /// Of its size on the lock.
    pub by: f32,
    pub shown: f32,
}

/// What there is to show, which decides what shows at all.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shows {
    pub song: bool,
    pub art: bool,
    pub artist: bool,
    pub missed: bool,
}

impl Item {
    /// The bar's widget it belongs to, and which of that widget's icons or texts it is.
    fn home(self) -> Option<(&'static str, bool, usize)> {
        Some(match self {
            Item::Title => ("media", true, 0),
            Item::Network => ("network", false, 0),
            Item::Bluetooth => ("bluetooth", false, 0),
            Item::Audio => ("audio", false, 0),
            Item::Power => ("session", false, 0),
            Item::Clock => ("clock", true, 0),
            Item::Date => ("clock", true, 1),
            _ => return None,
        })
    }

    /// The widget it comes out of though the bar does not show it.
    fn near(self) -> &'static str {
        match self {
            Item::Art | Item::Artist | Item::Previous | Item::Play | Item::Next => "media",
            Item::Bell | Item::Missed => "notifications",
            _ => "session",
        }
    }

    /// What of `portrait` it is.
    pub fn piece(self, portrait: &Portrait) -> Option<&Piece> {
        let (widget, text, index) = self.home()?;
        portrait
            .parts
            .iter()
            .find(|part| part.widget == widget)?
            .pieces
            .iter()
            .filter(|piece| matches!(piece.ink, Ink::Text { .. }) == text)
            .nth(index)
    }

    pub fn is_button(self) -> bool {
        matches!(
            self,
            Item::Previous | Item::Play | Item::Next | Item::Suspend | Item::Restart | Item::Power
        )
    }

    /// Placed by its left edge rather than its middle.
    pub fn from_left(self) -> bool {
        matches!(self, Item::Title | Item::Artist | Item::Missed)
    }

    /// Its size on a screen 900 tall.
    pub fn size(self) -> f32 {
        match self {
            Item::Clock => CLOCK,
            Item::Date => DATE,
            Item::Title => 16.0,
            Item::Artist | Item::Missed => 14.0,
            Item::Art => 56.0,
            _ => ICON,
        }
    }

    pub fn tint(self) -> u32 {
        match self {
            Item::Clock | Item::Title => WHITE,
            Item::Artist => SUBTEXT0,
            _ => TEXT,
        }
    }

    fn glyph(self) -> Option<PathBuf> {
        bundled(match self {
            Item::Previous => "skip-back",
            Item::Next => "skip-forward",
            Item::Play => "play",
            Item::Network => "wifi",
            Item::Bluetooth => "bluetooth",
            Item::Audio => "volume-2",
            Item::Bell => "bell",
            Item::Suspend => "moon",
            Item::Restart => "rotate-ccw",
            Item::Power => "power",
            _ => return None,
        })
    }

    /// Where it is in the bar, and whether that shows it.
    pub fn in_bar(self, portrait: &Portrait, ground: &Ground) -> Place {
        if let Some(piece) = self.piece(portrait) {
            let [x, y, w, h] = piece.rect;
            let size = match &piece.ink {
                Ink::Text { size, .. } => *size,
                Ink::Glyph { .. } => w,
            };
            return Place {
                at: (if self.from_left() { x } else { x + w / 2.0 }, y + h / 2.0),
                by: size / (self.size() * ground.k),
                shown: 1.0,
            };
        }
        let [x, y, w, h] = portrait
            .parts
            .iter()
            .find(|part| part.widget == self.near())
            .map_or(portrait.body, |part| part.rect);
        let by = match self {
            Item::Clock => 0.09,
            Item::Art | Item::Date => 0.5,
            _ => 0.6,
        };
        Place {
            at: (x + w / 2.0, y + h / 2.0),
            by: by / ground.k,
            shown: 0.0,
        }
    }

    /// Where it is on the lock; only the time and the date are on every screen.
    pub fn on_lock(self, ground: &Ground, main: bool, portrait: &Portrait, shows: Shows) -> Place {
        let (at, by, shown) = match self {
            Item::Art => (ground.middle(646.0, 812.0), 1.0, shows.art),
            Item::Title if shows.artist => (ground.middle(690.0, 801.0), 1.0, shows.song),
            Item::Title => (ground.middle(690.0, 812.0), 1.0, shows.song),
            Item::Artist => (ground.middle(690.0, 823.0), 1.0, shows.song && shows.artist),
            Item::Previous => (ground.middle(892.0, 812.0), 0.85, shows.song),
            Item::Play => (ground.middle(930.0, 812.0), 0.95, shows.song),
            Item::Next => (ground.middle(968.0, 812.0), 0.85, shows.song),
            Item::Network => (ground.top_right(1488.0, 44.0), 0.85, true),
            Item::Bluetooth => (ground.top_right(1522.0, 44.0), 0.85, true),
            Item::Audio => (ground.top_right(1556.0, 44.0), 0.85, true),
            Item::Bell => (ground.middle(738.0, 604.0), 0.75, shows.missed),
            Item::Missed => (ground.middle(754.0, 604.0), 1.0, shows.missed),
            Item::Suspend => (ground.bottom_right(1468.0, 852.0), 0.9, true),
            Item::Restart => (ground.bottom_right(1512.0, 852.0), 0.9, true),
            Item::Power => (ground.bottom_right(1556.0, 852.0), 0.9, true),
            Item::Clock => (ground.middle(800.0, 304.0), 1.0, true),
            Item::Date => (ground.middle(800.0, 424.0), 1.0, true),
        };
        let everywhere = matches!(self, Item::Clock | Item::Date);
        // The status icons say something only where the bar says it.
        let known = !matches!(self, Item::Network | Item::Bluetooth | Item::Audio)
            || self.piece(portrait).is_some();
        let strength = if matches!(self, Item::Bell | Item::Missed) {
            0.85
        } else {
            1.0
        };
        Place {
            at,
            by,
            shown: if shown && known && (main || everywhere) {
                strength
            } else {
                0.0
            },
        }
    }
}

/// Sends `spring` to `target`, unless it is already on its way there.
pub fn send(spring: &mut Spring, target: f32, config: SpringConfig, hold: Duration, now: Instant) {
    if spring.target() == target {
        return;
    }
    if hold.is_zero() {
        spring.retarget(target, config);
    } else {
        spring.retarget_at(target, config, now + hold);
    }
}

pub struct Flight {
    pub item: Item,
    /// The icon it is where the bar shows none.
    glyph: Option<PathBuf>,
    x: Spring,
    pub y: Hung,
    by: Spring,
    shown: Spring,
}

/// Where a flight goes and from what.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Way {
    /// To the lock rather than the bar.
    pub on: bool,
    /// The bar does not show it.
    pub hidden: bool,
    /// The screensaver gives way to the lock.
    pub melts: bool,
}

impl Flight {
    pub fn new(item: Item, place: Place) -> Self {
        Self {
            item,
            glyph: item.glyph(),
            x: Spring::new(place.at.0, POUR, 0.02),
            y: Hung::new(place.at.1),
            by: Spring::new(place.by, POUR, 0.0002),
            shown: Spring::new(place.shown, CONTENT_IN, 0.002),
        }
    }

    /// Is there at once, wherever it is to go.
    pub fn put(&mut self, place: Place) {
        self.x.reset(place.at.0);
        self.y.put(place.at.1);
        self.by.reset(place.by);
        self.shown.reset(place.shown);
    }

    /// Comes in where it is.
    pub fn appear(&mut self) {
        self.shown.retarget(1.0, CONTENT_IN);
    }

    /// Is where it is going at once.
    pub fn settle(&mut self) {
        self.put(Place {
            at: (self.x.target(), self.y.to()),
            by: self.by.target(),
            shown: self.shown.target(),
        });
    }

    /// Sends it to `place`.
    pub fn aim(&mut self, place: Place, way: Way, now: Instant) {
        let Way { on, hidden, melts } = way;
        let Ways { x, y, by } = hang::ways(self.item, on, melts);
        send(&mut self.x, place.at.0, x, Duration::ZERO, now);
        self.y.aim(place.at.1, y);
        let grows = self.item == Item::Clock && on && !melts;
        let hold = if grows { GROWS_AFTER } else { Duration::ZERO };
        send(&mut self.by, place.by, by, hold, now);
        let (config, hold) = if place.shown > 0.0 && on && melts {
            (APPEARS, hang::appears_after(hang::order(self.item)))
        } else if place.shown > 0.0 {
            let waits = on && hidden && self.shown.value() < 0.01;
            let hold = if waits { COMES_AFTER } else { Duration::ZERO };
            (CONTENT_IN, hold)
        } else {
            (CONTENT_OUT, Duration::ZERO)
        };
        send(&mut self.shown, place.shown, config, hold, now);
    }

    pub fn advance(&mut self, dt: f32, now: Instant) {
        for spring in [&mut self.x, &mut self.by, &mut self.shown] {
            spring.advance(dt, now);
        }
    }

    pub fn place(&self) -> Place {
        Place {
            at: (self.x.value(), self.y.at()),
            by: self.by.value().max(0.0),
            shown: self.shown.value().clamp(0.0, 1.0),
        }
    }

    /// Neither moving nor growing.
    pub fn still(&self) -> bool {
        self.x.is_settled() && self.y.is_settled() && self.by.is_settled()
    }

    pub fn is_settled(&self) -> bool {
        self.still() && self.shown.is_settled()
    }

    /// The icon it shows and its color, as the bar has them if it does.
    pub fn icon<'a>(&'a self, portrait: &'a Portrait) -> (Option<&'a Path>, u32) {
        match self.item.piece(portrait).map(|piece| &piece.ink) {
            Some(Ink::Glyph { path, color }) => (Some(Path::new(path)), *color),
            _ => (self.glyph.as_deref(), self.item.tint()),
        }
    }

    /// Near enough to where it goes that nobody could tell.
    pub fn landed(&self) -> bool {
        let near = |spring: &Spring, by: f32| (spring.value() - spring.target()).abs() < by;
        near(&self.x, 0.6) && (self.y.at() - self.y.to()).abs() < 0.6 && near(&self.shown, 0.03)
    }
}

#[cfg(test)]
#[path = "item_test.rs"]
mod tests;
