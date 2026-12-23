use super::state::Island;
use crate::{
    features::Outcome,
    key::{Key, Modifier},
    stage::{Mode, Panel},
};

impl Island {
    pub fn key(&mut self, key: &Key) {
        let Mode::Open(Panel::Feature(name)) = self.stage.mode else {
            return;
        };
        let features = self.stage.features.clone();
        let Some(feature) = features.get(name) else {
            return;
        };
        let mut outcome = Outcome::Close;
        self.stage
            .update_local(name, |local| outcome = feature.key(local, key));
        self.keyed(name, outcome);
    }

    /// Tells the open panel taking the keyboard that `modifier` came up.
    pub fn released(&mut self, modifier: Modifier) {
        let Mode::Open(Panel::Feature(name)) = self.stage.mode else {
            return;
        };
        let features = self.stage.features.clone();
        let Some(feature) = features.get(name) else {
            return;
        };
        let mut outcome = Outcome::Open;
        self.stage
            .update_local(name, |local| outcome = feature.released(local, modifier));
        self.keyed(name, outcome);
    }

    fn keyed(&mut self, name: &'static str, outcome: Outcome) {
        match outcome {
            Outcome::Open => self.local_changed(name),
            Outcome::Close => self.set_mode(Mode::Collapsed),
        }
    }
}
