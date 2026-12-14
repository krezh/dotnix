//! Which of molt's screens this island shows, and the one it is leaving: a tool grows out of its
//! card on Home and shrinks back into it.

use std::{cell::Cell, rc::Rc, time::Instant};

use molt_core::build::Target;

use crate::{features::Local, spring::Spring, stage::GROW_SPRING};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Screen {
    #[default]
    Home,
    Inputs,
    Watchlist,
    Search,
    Cleanup,
    /// A build of the target, and once it is built, its review.
    Build(Target),
    /// The saved builds.
    History,
    /// A saved build, read-only in the review, over History.
    Saved,
    /// A changed package's release notes, over the review it was opened from.
    Notes(Reviewed),
    /// A changed file's diff, by its place in the review's files.
    Diff(Reviewed, usize),
}

/// The review release notes or a diff open over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reviewed {
    /// The latest build of the target.
    Build(Target),
    Saved,
}

impl Reviewed {
    pub const fn screen(self) -> Screen {
        match self {
            Reviewed::Build(target) => Screen::Build(target),
            Reviewed::Saved => Screen::Saved,
        }
    }
}

impl Screen {
    /// Home's card it grows out of, by the name the card is drawn under.
    pub fn card(self) -> Option<&'static str> {
        match self {
            Screen::Home | Screen::Saved | Screen::Notes(_) | Screen::Diff(..) => None,
            Screen::Inputs => Some("molt-home-card-Inputs"),
            Screen::Watchlist => Some("molt-home-card-Watchlist"),
            Screen::Search => Some("molt-home-card-Search"),
            Screen::Cleanup => Some("molt-home-card-Cleanup"),
            Screen::History => Some("molt-home-card-History"),
            Screen::Build(Target::NixOs) => Some("molt-home-card-Target(NixOs)"),
            Screen::Build(Target::HomeManager) => Some("molt-home-card-Target(HomeManager)"),
        }
    }

    /// How far in it lies: Home, a tool on it, or something a tool opens.
    pub const fn depth(self) -> u8 {
        match self {
            Screen::Home => 0,
            Screen::Saved
            | Screen::Notes(Reviewed::Build(_))
            | Screen::Diff(Reviewed::Build(_), _) => 2,
            Screen::Notes(Reviewed::Saved) | Screen::Diff(Reviewed::Saved, _) => 3,
            _ => 1,
        }
    }

    /// Molt's window size for it, narrowed to fit the island's surface.
    pub fn size(self) -> (f32, f32) {
        match self {
            Screen::Home => (900.0, 790.0),
            _ => (1192.0, 780.0),
        }
    }
}

/// Where typing goes: nowhere until a field is clicked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Focus {
    #[default]
    None,
    Filter,
    Pin,
    /// The field to track another pull request.
    Track,
    /// The journal history cleanup keeps.
    Journals,
}

pub struct Passing {
    pub from: Option<Screen>,
    pub at: Spring,
    pub width: Rc<Cell<Option<f32>>>,
}

impl Default for Passing {
    fn default() -> Self {
        Self {
            from: None,
            at: Spring::new(1.0, GROW_SPRING, 0.001),
            width: Rc::default(),
        }
    }
}

#[derive(Default)]
pub struct View {
    pub screen: Screen,
    pub passing: Passing,
    pub focus: Focus,
    /// Minimized rather than closed, so it opens again where it was.
    pub minimized: bool,
}

impl View {
    /// As the panel opens: on the build or switch `underway`, else where it was minimized, else
    /// on Home.
    pub fn opened(&mut self, underway: Option<Target>) {
        let screen = match underway {
            Some(target) => Screen::Build(target),
            None if self.minimized => self.screen,
            None => Screen::Home,
        };
        *self = View {
            screen,
            ..View::default()
        };
    }

    pub fn open(&mut self, screen: Screen) {
        if screen == self.screen {
            return;
        }
        let back = self.passing.from == Some(screen);
        let at = if back {
            1.0 - self.passing.at.value()
        } else {
            0.0
        };
        self.passing.from = Some(self.screen);
        self.passing.width.set(None);
        self.screen = screen;
        self.focus = Focus::None;
        self.passing.at.reset(at);
        self.passing.at.retarget(1.0, GROW_SPRING);
    }
}

impl Local for View {
    fn panel_size(&self) -> Option<(f32, f32)> {
        Some(self.screen.size())
    }

    /// Molt is worked with the pointer: it takes the keys only while a clicked field takes typing.
    fn keyboard(&self) -> bool {
        self.focus != Focus::None
    }

    fn let_go(&mut self) {
        self.focus = Focus::None;
    }

    /// `history` opens on History, which reads the saved builds as Home does when the panel opens.
    fn show(&mut self, view: &str) {
        if view == "history" {
            self.open(Screen::History);
        }
    }

    fn advance(&mut self, dt: f32, now: Instant) {
        self.passing.at.advance(dt, now);
        if self.passing.at.is_settled() {
            self.passing.from = None;
        }
    }

    fn is_settled(&self) -> bool {
        self.passing.at.is_settled()
    }
}

#[cfg(test)]
#[path = "view_test.rs"]
mod tests;
