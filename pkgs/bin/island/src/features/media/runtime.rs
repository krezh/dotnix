use super::{
    mpris::{self, Control, Player, Players},
    spectrum::{self, Shown},
};
use crate::{features::Feed, sync::Watching};

pub struct Media {
    player: Option<Player>,
    spectrum: Shown,
}

impl Media {
    pub(super) fn send(&self, control: Control) {
        if let Some(player) = &self.player {
            player.send(control);
        }
    }

    /// The panel's spectrum now.
    pub(super) fn levels(&self) -> Vec<f32> {
        self.spectrum.levels()
    }

    /// Measures the panel's spectrum until dropped.
    pub(super) fn watch(&self) -> Watching {
        self.spectrum.watch()
    }

    pub(super) fn start(feed: Feed<Players>) -> Self {
        let shown = Shown::beside(feed.live_wanted());
        spectrum::start(feed.clone(), shown.clone());
        Self {
            player: mpris::start(feed),
            spectrum: shown,
        }
    }
}
