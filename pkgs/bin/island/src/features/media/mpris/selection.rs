use super::artwork::art;
use super::model::{Players, Track};
use super::worker::Event;
use crate::picture;
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::Sender;

/// What the worker keeps between readings to choose the player island follows.
#[derive(Default)]
pub(super) struct Following {
    /// The player followed last, followed again while none plays.
    preferred: Option<String>,
    /// Picked in the panel, and followed until another player starts playing.
    pub(super) picked: Option<String>,
    /// Each player's last track, shown once it stops.
    last: HashMap<String, Track>,
    /// The players playing at the last reading.
    playing: HashSet<String>,
}

impl Following {
    fn choose(&mut self, all: &[Track]) -> Option<usize> {
        let started = all
            .iter()
            .find(|track| track.playing && !self.playing.contains(&track.player))
            .map(|track| track.player.clone());
        self.playing = all
            .iter()
            .filter(|track| track.playing)
            .map(|track| track.player.clone())
            .collect();
        if let Some(started) = started
            && self
                .picked
                .as_ref()
                .is_some_and(|picked| *picked != started)
        {
            self.picked = None;
        }
        let named = |name: &Option<String>| {
            all.iter()
                .position(|track| !track.stopped && Some(&track.player) == name.as_ref())
        };
        let followed = named(&self.picked)
            .or_else(|| named(&self.preferred).filter(|index| all[*index].playing))
            .or_else(|| all.iter().position(|track| !track.stopped && track.playing))
            .or_else(|| named(&self.preferred))
            .or_else(|| all.iter().position(|track| !track.stopped));
        if let Some(index) = followed {
            self.preferred = Some(all[index].player.clone());
        }
        followed
    }

    pub(super) fn select(&mut self, read: Vec<Track>, changed: &Sender<Event>) -> Players {
        let mut all = Vec::new();
        for mut track in read {
            if !track.stopped {
                track.art = track.art_url.as_deref().and_then(|url| art(url, changed));
                track.tint = track.art.as_deref().and_then(picture::file_color);
                self.last.insert(track.player.clone(), track.clone());
                all.push(track);
            } else if let Some(last) = self.last.get(&track.player) {
                all.push(Track {
                    stopped: true,
                    playing: false,
                    shuffle: track.shuffle,
                    repeat: track.repeat,
                    read_at: track.read_at,
                    ..last.clone()
                });
            }
        }
        self.last
            .retain(|player, _| all.iter().any(|track| track.player == *player));
        all.sort_by(|a, b| (&a.identity, &a.player).cmp(&(&b.identity, &b.player)));
        let followed = self.choose(&all);
        Players { all, followed }
    }
}

#[cfg(test)]
#[path = "selection_test.rs"]
mod tests;
