use std::time::Instant;

use super::{
    list::{self, Held},
    state::{State, link},
};
use crate::{components::rows::Rows, features::Local, spring::Spring, stage::SHAPE_SPRING};

/// Each island's own part of the panel: its rows, and the field as it is typed in.
pub struct View {
    pub link: String,
    pub focused: bool,
    /// Handed to the engine, which has not answered yet.
    pub busy: bool,
    /// Why what the field holds was turned down, until it is typed in again.
    pub wrong: bool,
    /// Kept while the line folds away.
    pub reason: String,
    pub told: Spring,
    pub rows: Rows<Held>,
    pasted: u64,
    added: u64,
    refused: u64,
}

impl Default for View {
    fn default() -> Self {
        Self {
            link: String::new(),
            focused: false,
            busy: false,
            wrong: false,
            reason: String::new(),
            told: Spring::new(0.0, SHAPE_SPRING, 0.002),
            rows: Rows::default(),
            pasted: 0,
            added: 0,
            refused: 0,
        }
    }
}

impl View {
    /// What to hand to the engine, if the field holds a link.
    pub fn submit(&mut self) -> Option<String> {
        if self.busy || self.link.trim().is_empty() {
            return None;
        }
        match link(&self.link) {
            Ok(link) => {
                self.busy = true;
                Some(link)
            }
            Err(reason) => {
                self.turn_down(reason.to_owned());
                None
            }
        }
    }

    fn turn_down(&mut self, reason: String) {
        self.wrong = true;
        self.reason = reason;
        self.told.retarget(1.0, SHAPE_SPRING);
    }

    /// What the field holds changed.
    pub fn typed(&mut self) {
        self.link.retain(|letter| !letter.is_control());
        self.wrong = false;
        self.told.retarget(0.0, SHAPE_SPRING);
    }

    pub fn sync(&mut self, state: &State, animate: bool) {
        if let Some((number, text)) = &state.pasted
            && *number != self.pasted
        {
            self.pasted = *number;
            if self.focused && !self.busy {
                self.link.push_str(text.trim());
                self.typed();
            }
        }
        let adding = &state.adding;
        if adding.added != self.added {
            self.added = adding.added;
            if std::mem::take(&mut self.busy) {
                self.link.clear();
                self.typed();
            }
        }
        if adding.refused != self.refused {
            self.refused = adding.refused;
            if std::mem::take(&mut self.busy) {
                self.turn_down(adding.reason.clone());
            }
        }
        list::layout(&mut self.rows, &state.downloads, animate);
    }
}

impl Local for View {
    fn advance(&mut self, dt: f32, now: Instant) {
        self.told.advance(dt, now);
        self.rows.advance(dt, now);
    }

    fn is_settled(&self) -> bool {
        self.told.is_settled() && self.rows.is_settled()
    }

    /// Worked with the pointer: it takes the keys only while the field is typed in.
    fn keyboard(&self) -> bool {
        self.focused
    }

    fn let_go(&mut self) {
        self.focused = false;
    }

    fn panel_closed(&mut self) {
        self.focused = false;
        self.wrong = false;
        self.told.reset(0.0);
    }
}

#[cfg(test)]
#[path = "view_test.rs"]
mod tests;
