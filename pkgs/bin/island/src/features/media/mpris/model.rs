use std::path::PathBuf;
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Repeat {
    Off,
    All,
    One,
}

impl Repeat {
    pub(super) fn read(status: &str) -> Option<Self> {
        match status {
            "None" => Some(Self::Off),
            "Playlist" => Some(Self::All),
            "Track" => Some(Self::One),
            _ => None,
        }
    }

    pub(super) fn word(self) -> &'static str {
        match self {
            Self::Off => "None",
            Self::All => "Playlist",
            Self::One => "Track",
        }
    }

    /// Off, then all, then one, then off again.
    pub fn next(self) -> Self {
        match self {
            Self::Off => Self::All,
            Self::All => Self::One,
            Self::One => Self::Off,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub player: String,
    pub identity: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub art: Option<PathBuf>,
    /// The palette's color the art shows most of.
    pub tint: Option<u32>,
    pub length: Option<f64>,
    pub position: f64,
    pub playing: bool,
    /// The player stopped or let go of its track; this is the last one it had.
    pub stopped: bool,
    /// `None` when the player cannot shuffle.
    pub shuffle: Option<bool>,
    /// `None` when the player cannot repeat.
    pub repeat: Option<Repeat>,
    pub can_next: bool,
    pub can_previous: bool,
    pub read_at: Instant,
    pub(super) track_id: Option<String>,
    pub(super) art_url: Option<String>,
}

/// Every player with a track, and the one island follows: the one playing, or the one picked.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Players {
    pub all: Vec<Track>,
    pub(super) followed: Option<usize>,
}

impl Players {
    /// What island follows; `None` while every player is stopped.
    pub fn current(&self) -> Option<&Track> {
        self.all.get(self.followed?)
    }

    /// The players with a track now, which the panel can switch between.
    pub fn live(&self) -> impl Iterator<Item = &Track> {
        self.all.iter().filter(|track| !track.stopped)
    }

    /// The players stopped, each with its last track.
    pub fn stopped(&self) -> impl Iterator<Item = &Track> {
        self.all.iter().filter(|track| track.stopped)
    }

    pub(super) fn same(&self, other: &Players) -> bool {
        self.followed == other.followed
            && self.all.len() == other.all.len()
            && self.all.iter().zip(&other.all).all(|(a, b)| a.same(b))
    }
}

#[cfg(test)]
impl Track {
    pub fn sample(player: &str, title: &str, playing: bool, length: Option<f64>) -> Self {
        Self {
            player: player.to_owned(),
            identity: player.to_owned(),
            title: title.to_owned(),
            artist: "Artist".to_owned(),
            album: "Album".to_owned(),
            art: None,
            tint: Some(crate::theme::PEACH),
            length,
            position: 10.0,
            playing,
            stopped: false,
            shuffle: Some(false),
            repeat: Some(Repeat::Off),
            can_next: true,
            can_previous: true,
            read_at: Instant::now(),
            track_id: None,
            art_url: None,
        }
    }
}

#[cfg(test)]
impl Players {
    pub fn sample(all: Vec<Track>, followed: Option<usize>) -> Self {
        Self { all, followed }
    }
}

impl Track {
    pub fn position_now(&self) -> f64 {
        let elapsed = if self.playing {
            self.read_at.elapsed().as_secs_f64()
        } else {
            0.0
        };
        let position = self.position + elapsed;
        self.length.map_or(position, |length| position.min(length))
    }

    fn same(&self, other: &Track) -> bool {
        Track {
            read_at: other.read_at,
            position: other.position,
            ..self.clone()
        } == *other
            && (self.position_now() - other.position_now()).abs() < 2.0
    }
}
