//! The groups keybinds are shown in, and the tabs over them.

use crate::{
    theme::{GREEN, LAVENDER, MAUVE, PEACH, PINK, RED, SAPPHIRE, TEAL, YELLOW},
    units::capitalise,
};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) enum Group {
    Island,
    Apps,
    Windows,
    Focus,
    Move,
    Workspaces,
    Media,
    Session,
    /// A layer of keybinds another keybind enters, by its name.
    Submap(String),
}

/// The tabs after All, in order; submaps show only under All.
pub(super) const TABS: [Group; 8] = [
    Group::Island,
    Group::Apps,
    Group::Windows,
    Group::Focus,
    Group::Move,
    Group::Workspaces,
    Group::Media,
    Group::Session,
];

impl Group {
    pub(super) fn label(&self) -> String {
        match self {
            Group::Island => "Island".to_owned(),
            Group::Apps => "Apps".to_owned(),
            Group::Windows => "Windows".to_owned(),
            Group::Focus => "Focus".to_owned(),
            Group::Move => "Move & size".to_owned(),
            Group::Workspaces => "Workspaces".to_owned(),
            Group::Media => "Media & hardware".to_owned(),
            Group::Session => "Session".to_owned(),
            Group::Submap(name) => format!("{} · submap", capitalise(name)),
        }
    }

    /// Its tab's label, shorter where the strip is tight.
    pub(super) fn tab(&self) -> &'static str {
        match self {
            Group::Island => "Island",
            Group::Apps => "Apps",
            Group::Windows => "Windows",
            Group::Focus => "Focus",
            Group::Move => "Move",
            Group::Workspaces => "Workspaces",
            Group::Media => "Media",
            Group::Session => "Session",
            Group::Submap(_) => "Submap",
        }
    }

    pub(super) fn color(&self) -> u32 {
        match self {
            Group::Island => LAVENDER,
            Group::Apps => PEACH,
            Group::Windows => MAUVE,
            Group::Focus => SAPPHIRE,
            Group::Move => TEAL,
            Group::Workspaces => GREEN,
            Group::Media => YELLOW,
            Group::Session => RED,
            Group::Submap(_) => PINK,
        }
    }

    pub(super) fn glyph(&self) -> &'static str {
        match self {
            Group::Island => "keybinds-island",
            Group::Apps => "keybinds-apps",
            Group::Windows => "keybinds-windows",
            Group::Focus => "keybinds-focus",
            Group::Move => "keybinds-move",
            Group::Workspaces => "keybinds-workspaces",
            Group::Media => "keybinds-media",
            Group::Session => "keybinds-session",
            Group::Submap(_) => "keybinds-submap",
        }
    }

    /// Where umbriel lists an action, as one of these; Hyprland's dispatchers are given the same
    /// names.
    pub(super) fn of_hint(hint: &str) -> Option<Self> {
        Some(match hint {
            "Apps" | "Screencasting" => Group::Apps,
            "Focus" => Group::Focus,
            "Move & size" => Group::Move,
            "Windows" | "Scratchpad" => Group::Windows,
            "Workspaces" | "Overview" => Group::Workspaces,
            "System" => Group::Session,
            _ => return None,
        })
    }
}
