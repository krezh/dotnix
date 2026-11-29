//! What is playing: cover art in a card tinted by it, title, artist and album, a seek bar that can
//! be a live spectrum, and play controls, with a switch between players when several are open.
//! Every change moves: a new track is dealt on over the last one, the tint eases, the play button
//! folds between its shapes, and when nothing plays the card folds into a row among the players
//! that stopped, each with its last track to play again.

use std::path::PathBuf;

use crate::panel::SharedString;

use crate::{
    components::{slider::Slider, tabs::Select},
    panel::Handler,
};

/// A picture of what plays: its art, or a glyph on its tint.
#[derive(Clone)]
pub struct Cover {
    pub art: Option<PathBuf>,
    pub glyph: Option<PathBuf>,
}

/// One of the players to switch between, and how far it is lit as playing, 0 to 1.
pub struct PlayerTab {
    pub name: SharedString,
    pub lit: f32,
}

/// A button that is on or off, such as shuffle, with how far it is on, 0 to 1.
pub struct Toggle {
    pub glyph: Option<PathBuf>,
    pub on: f32,
    /// A small mark at its corner and how far it has grown, such as the 1 of repeating one.
    pub corner: Option<(SharedString, f32)>,
    pub label: SharedString,
    pub on_click: Handler,
}

/// What showed before, while what replaces it is dealt on over it.
pub struct Leaving {
    pub cover: Cover,
    pub title: SharedString,
    pub artist: SharedString,
    pub album: SharedString,
}

pub struct PlayerView {
    pub cover: Cover,
    /// The card's color: the art's, or the player's, as it eases from the last one.
    pub tint: u32,
    pub title: SharedString,
    pub artist: SharedString,
    /// Empty when there is none.
    pub album: SharedString,
    /// What showed before, dealt over: `swap` runs from 0 as the change starts to 1 once it has
    /// landed, from the side `dir` says, 1 from the right and -1 from the left.
    pub leaving: Option<Leaving>,
    pub swap: f32,
    pub dir: f32,
    /// How lit it is as playing, 0 paused to 1 playing: the glow, and the cover's brightness.
    pub lit: f32,
    /// The play button's shape, 0 the pause bars to 1 the play triangle.
    pub paused: f32,
    /// How far it shows something live rather than a track, 0 to 1.
    pub live: f32,
    /// The player's name, shown alone when it is the only one.
    pub source: SharedString,
    /// Several players: each, the followed one, and picking another. Empty for one.
    pub players: Vec<PlayerTab>,
    pub followed: usize,
    pub on_follow: Option<Select>,
    /// Across the card under the cover: a seek bar, or a spectrum showing the position.
    pub seek: Slider,
    /// Under the seek bar at either end, such as where it is and how long it lasts.
    pub start: SharedString,
    pub end: SharedString,
    /// A word in a red badge at the start, such as for a live stream; it grows in with `live`.
    pub badge: SharedString,
    pub previous: Option<PathBuf>,
    pub next: Option<PathBuf>,
    pub on_play: Handler,
    /// `None` when the player cannot.
    pub on_previous: Option<Handler>,
    pub on_next: Option<Handler>,
    /// Either side of the transport; `None` when the player cannot, and shrinking away with `live`.
    pub shuffle: Option<Toggle>,
    pub repeat: Option<Toggle>,
    /// How far the card has folded into a row among `stopped`, 0 to 1, as when nothing plays.
    pub fold: f32,
    /// Over the rows once folded.
    pub caption: SharedString,
    /// The other players that stopped, under it once folded.
    pub stopped: Vec<Stopped>,
}

/// A player that stopped, with its last track.
pub struct Stopped {
    pub id: SharedString,
    pub cover: Cover,
    pub tint: u32,
    pub title: SharedString,
    pub detail: SharedString,
    pub play: Option<PathBuf>,
    pub on_play: Handler,
}
