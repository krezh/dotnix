use std::time::Instant;

use super::state::{App, Phase, State};
use crate::{
    features::Local,
    presence::Presence,
    stage::{SHAPE_SPRING, Stance},
};

/// Each island's part of the session ending: every screen shows the card in its middle and
/// switches off there, with the apps' rows easing out as they close.
pub struct Exit {
    stance: Stance,
    pub(super) rows: Presence<App>,
}

impl Default for Exit {
    fn default() -> Self {
        Self {
            stance: Stance::Bar,
            rows: Presence::new(SHAPE_SPRING),
        }
    }
}

impl Local for Exit {
    fn advance(&mut self, dt: f32, now: Instant) {
        self.rows.advance(dt, now);
    }

    fn is_settled(&self) -> bool {
        self.rows.is_settled()
    }

    fn popup(&self) -> bool {
        self.stance.centered()
    }

    fn stance(&self) -> Stance {
        self.stance
    }
}

pub(super) fn sync(state: &State, exit: &mut Exit, animate: bool) {
    let Some(leaving) = &state.leaving else {
        exit.stance = Stance::Bar;
        exit.rows.sync(&[], false);
        return;
    };
    exit.stance = match &leaving.phase {
        Phase::Off => Stance::Off,
        Phase::Closing => Stance::Center {
            busy: Some(leaving.action.color()),
        },
        _ => Stance::Center { busy: None },
    };
    let rows: Vec<(String, App)> = leaving
        .apps
        .iter()
        .map(|app| (app.key.clone(), app.clone()))
        .collect();
    exit.rows.sync(&rows, animate);
}
