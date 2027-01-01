//! What an island can show and how it asks for the input it needs.

use crate::features;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Panel {
    /// The dashboard's overview: every feature's switches and cards together.
    Dashboard,
    /// Connected peripherals with their live telemetry and actions.
    Devices,
    Feature(&'static str),
    /// Every feature pop-up with something to show, together, such as an OSD below notification
    /// cards.
    Popups,
}

/// What an island needs covers over the outputs for while something of it is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grab {
    None,
    /// Clicks outside the island, leaving the keyboard with the focused window.
    Clicks,
    /// The keyboard, and clicks outside the island; a panel that stays open lets go of the keyboard
    /// on such a click rather than closing.
    Keyboard,
}

impl Panel {
    /// Feature panels' layers follow these.
    const ALL: [Panel; 3] = [Panel::Popups, Panel::Dashboard, Panel::Devices];

    pub fn name(self) -> &'static str {
        match self {
            Panel::Dashboard => "dashboard",
            Panel::Devices => "devices",
            Panel::Popups => "popups",
            Panel::Feature(name) => features::panel_of(name).unwrap_or(name),
        }
    }

    pub(super) fn takes_keyboard(self) -> bool {
        matches!(self, Panel::Feature(name) if features::keyboard(name))
    }

    pub fn parse(name: &str) -> Option<Self> {
        if name == Panel::Dashboard.name() {
            Some(Panel::Dashboard)
        } else if name == Panel::Devices.name() {
            Some(Panel::Devices)
        } else {
            features::panel_named(name).map(Panel::Feature)
        }
    }

    pub fn layer(self) -> usize {
        let feature = |name| {
            features::NAMES
                .iter()
                .position(|feature| *feature == name)
                .unwrap_or(0)
        };
        let index = match self {
            Panel::Feature(name) => Self::ALL.len() + feature(name),
            _ => Self::ALL.iter().position(|kind| *kind == self).unwrap_or(0),
        };
        index + 1
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Collapsed,
    Open(Panel),
}

pub const LAYERS: usize = Panel::ALL.len() + features::NAMES.len() + 1;
pub const COLLAPSED_LAYER: usize = 0;
