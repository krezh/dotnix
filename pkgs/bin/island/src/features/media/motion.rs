//! How the music panel moves: a new track dealt on over the last, the tint easing round the hue
//! wheel, the play button folding between its shapes, the glow and cover dimming as it pauses,
//! the playhead sweeping on a jump, live streams settling the bars, the toggles easing on, and
//! the card folding into a row when nothing plays. Every spring is critically damped, so nothing
//! overshoots.

use std::{collections::HashMap, path::PathBuf, time::Instant};

use super::mpris::{Players, Repeat, Track};
use crate::{
    features::Local,
    spring::{Spring, SpringConfig},
    theme,
};

/// As island's other panels move.
const MOTION: SpringConfig = SpringConfig::new(420.0, 41.0, 1.0);
const EPSILON: f32 = 0.001;
/// A position this far from where the last reading puts it now was a seek, not time passing.
const JUMP: f64 = 1.5;

fn spring(value: f32) -> Spring {
    Spring::new(value, MOTION, EPSILON)
}

/// What showed before a track or player change, dealt over by what replaces it.
#[derive(Clone)]
pub struct Left {
    pub art: Option<PathBuf>,
    pub live: bool,
    pub title: String,
    pub artist: String,
    pub album: String,
}

/// The track the card showed at the last reading.
struct Seen {
    player: String,
    index: usize,
    title: String,
    artist: String,
    album: String,
    art: Option<PathBuf>,
    live: bool,
    track: Track,
}

pub struct Motion {
    /// Where the pointer is along the seek bar, from 0 to 1, while it is over it.
    pub pointer: Option<f32>,
    bubble: Spring,
    seen: Option<Seen>,
    /// The card's player, kept so it can fold into its row when nothing plays.
    pub followed: Option<String>,
    /// From 0 as a change starts to 1 once the new track has landed.
    swap: Spring,
    pub dir: f32,
    pub leaving: Option<Left>,
    /// The way the next change goes, set by the previous and next buttons.
    pub skip: f32,
    tint: [Spring; 3],
    lit: Spring,
    paused: Spring,
    live: Spring,
    fold: Spring,
    /// Added to the playhead's place, easing to nothing after a jump.
    head: Spring,
    shuffle: Spring,
    repeat: Spring,
    one: Spring,
    dots: HashMap<String, Spring>,
}

impl Default for Motion {
    fn default() -> Self {
        Self {
            pointer: None,
            bubble: spring(0.0),
            seen: None,
            followed: None,
            swap: spring(1.0),
            dir: 1.0,
            leaving: None,
            skip: 0.0,
            tint: [spring(0.0), spring(0.0), spring(0.0)],
            lit: spring(1.0),
            paused: spring(0.0),
            live: spring(0.0),
            fold: spring(0.0),
            head: spring(0.0),
            shuffle: spring(0.0),
            repeat: spring(0.0),
            one: spring(0.0),
            dots: HashMap::new(),
        }
    }
}

/// The art's color, or the player's own without art.
pub fn tint_of(track: &Track) -> u32 {
    track
        .tint
        .unwrap_or_else(|| theme::app_color(&track.identity))
}

fn fraction(track: &Track) -> f32 {
    track.length.map_or(0.0, |length| {
        (track.position_now() / length.max(1.0)) as f32
    })
}

impl Motion {
    pub fn swap(&self) -> f32 {
        self.swap.value()
    }

    pub fn tint(&self) -> u32 {
        theme::from_oklch(self.tint.each_ref().map(Spring::value))
    }

    pub fn lit(&self) -> f32 {
        self.lit.value()
    }

    pub fn paused(&self) -> f32 {
        self.paused.value()
    }

    pub fn live(&self) -> f32 {
        self.live.value()
    }

    pub fn fold(&self) -> f32 {
        self.fold.value()
    }

    pub fn head(&self) -> f32 {
        self.head.value()
    }

    pub fn shuffle(&self) -> f32 {
        self.shuffle.value()
    }

    pub fn repeat(&self) -> f32 {
        self.repeat.value()
    }

    pub fn one(&self) -> f32 {
        self.one.value()
    }

    pub fn bubble(&self) -> f32 {
        self.bubble.value()
    }

    pub fn dot(&self, player: &str) -> f32 {
        self.dots.get(player).map_or(0.0, Spring::value)
    }

    pub fn point(&mut self, at: Option<f32>) {
        self.pointer = at.or(self.pointer);
        self.bubble
            .retarget(if at.is_some() { 1.0 } else { 0.0 }, MOTION);
    }

    /// The track the card shows: the one followed, or once every player stopped, the last one
    /// it followed, folded into its row.
    pub fn shown<'a>(&self, players: &'a Players) -> Option<&'a Track> {
        players.current().or_else(|| {
            players
                .stopped()
                .find(|track| Some(&track.player) == self.followed.as_ref())
                .or_else(|| players.stopped().next())
        })
    }

    fn set_tint(&mut self, rgb: u32, animate: bool) {
        let mut target = theme::oklch(rgb);
        let hue = self.tint[2].value();
        target[2] = hue + (target[2] - hue + 540.0).rem_euclid(360.0) - 180.0;
        for (spring, value) in self.tint.iter_mut().zip(target) {
            if animate {
                spring.retarget(value, MOTION);
            } else {
                spring.reset(value);
            }
        }
    }

    fn set(spring: &mut Spring, value: f32, animate: bool) {
        if animate {
            spring.retarget(value, MOTION);
        } else {
            spring.reset(value);
        }
    }

    /// Follows `players` to what it shows now, moving from what it showed before.
    pub fn sync(&mut self, players: &Players, animate: bool) {
        let animate = animate && self.seen.is_some();
        let live: Vec<&Track> = players.live().collect();
        for track in &live {
            let dot = self
                .dots
                .entry(track.player.clone())
                .or_insert_with(|| spring(0.0));
            Self::set(dot, if track.playing { 1.0 } else { 0.0 }, animate);
        }
        self.dots
            .retain(|player, _| live.iter().any(|track| track.player == *player));
        let stopped = players.current().is_none();
        let Some(track) = self.shown(players).cloned() else {
            Self::set(&mut self.fold, 1.0, animate);
            self.seen = None;
            return;
        };
        let index = live
            .iter()
            .position(|shown| shown.player == track.player)
            .unwrap_or_default();
        let shown = Seen {
            player: track.player.clone(),
            index,
            title: track.title.clone(),
            artist: track.artist.clone(),
            album: track.album.clone(),
            art: track.art.clone(),
            live: track.length.is_none(),
            track: track.clone(),
        };
        if let Some(seen) = &self.seen {
            let changed = seen.player != shown.player
                || seen.title != shown.title
                || seen.artist != shown.artist
                || seen.album != shown.album
                || seen.art != shown.art;
            if changed && animate {
                tracing::debug!(
                    from = seen.title,
                    from_player = seen.player,
                    from_art = ?seen.art,
                    to = shown.title,
                    to_player = shown.player,
                    to_art = ?shown.art,
                    "dealing a new track on"
                );
                self.dir = if seen.player != shown.player {
                    if shown.index >= seen.index { 1.0 } else { -1.0 }
                } else if self.skip != 0.0 {
                    self.skip
                } else {
                    1.0
                };
                self.leaving = Some(Left {
                    art: seen.art.clone(),
                    live: seen.live,
                    title: seen.title.clone(),
                    artist: seen.artist.clone(),
                    album: seen.album.clone(),
                });
                self.swap.reset(0.0);
                self.swap.retarget(1.0, MOTION);
            }
            if changed && !animate {
                self.leaving = None;
                self.swap.reset(1.0);
            }
            let was = fraction(&seen.track);
            let now = fraction(&track);
            let jumped = changed || (seen.track.position_now() - track.position_now()).abs() > JUMP;
            if jumped && animate && seen.track.length.is_some() {
                self.head.reset(self.head.value() + was - now);
                self.head.retarget(0.0, MOTION);
            }
        }
        self.skip = 0.0;
        self.followed = Some(track.player.clone());
        self.set_tint(tint_of(&track), animate);
        Self::set(
            &mut self.lit,
            if track.playing { 1.0 } else { 0.0 },
            animate,
        );
        Self::set(
            &mut self.paused,
            if track.playing { 0.0 } else { 1.0 },
            animate,
        );
        Self::set(
            &mut self.live,
            if track.length.is_none() { 1.0 } else { 0.0 },
            animate,
        );
        Self::set(&mut self.fold, if stopped { 1.0 } else { 0.0 }, animate);
        Self::set(
            &mut self.shuffle,
            if track.shuffle == Some(true) {
                1.0
            } else {
                0.0
            },
            animate,
        );
        let repeat = track.repeat.unwrap_or(Repeat::Off);
        Self::set(
            &mut self.repeat,
            if repeat == Repeat::Off { 0.0 } else { 1.0 },
            animate,
        );
        Self::set(
            &mut self.one,
            if repeat == Repeat::One { 1.0 } else { 0.0 },
            animate,
        );
        self.seen = Some(shown);
    }

    fn springs(&self) -> impl Iterator<Item = &Spring> {
        [
            &self.bubble,
            &self.swap,
            &self.lit,
            &self.paused,
            &self.live,
            &self.fold,
            &self.head,
            &self.shuffle,
            &self.repeat,
            &self.one,
        ]
        .into_iter()
        .chain(&self.tint)
        .chain(self.dots.values())
    }
}

impl Local for Motion {
    fn advance(&mut self, dt: f32, now: Instant) {
        for spring in [
            &mut self.bubble,
            &mut self.swap,
            &mut self.lit,
            &mut self.paused,
            &mut self.live,
            &mut self.fold,
            &mut self.head,
            &mut self.shuffle,
            &mut self.repeat,
            &mut self.one,
        ]
        .into_iter()
        .chain(&mut self.tint)
        .chain(self.dots.values_mut())
        {
            spring.advance(dt, now);
        }
        if self.swap.is_settled() {
            self.leaving = None;
        }
        if self.bubble.is_settled() && self.bubble.value() < EPSILON {
            self.pointer = None;
        }
    }

    fn is_settled(&self) -> bool {
        self.springs().all(Spring::is_settled)
    }

    fn panel_closed(&mut self) {
        self.pointer = None;
        self.bubble.reset(0.0);
    }
}

#[cfg(test)]
#[path = "motion_test.rs"]
mod tests;
