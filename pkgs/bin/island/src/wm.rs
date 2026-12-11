#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Workspace {
    /// The compositor's own name for it, kept while it lives; only ever compared.
    pub id: String,
    pub occupied: bool,
    pub urgent: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Monitor {
    pub name: String,
    /// Logical pixels.
    pub x: i32,
    pub y: i32,
    /// Logical, after scaling and rotation.
    pub width: i32,
    pub height: i32,
    pub focused: bool,
    /// A [`Workspace`]'s id.
    pub active: Option<String>,
    pub fullscreen: bool,
    pub workspaces: Vec<Workspace>,
}

/// Where a window is: a workspace, by its [`Workspace`] id and the name it shows, or a special
/// one by its name.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Place {
    Workspace { id: String, name: String },
    Special(String),
}

impl Place {
    pub fn label(&self) -> String {
        match self {
            Place::Workspace { name, .. } => format!("Workspace {name}"),
            Place::Special(name) if name == "special" => "Special workspace".to_owned(),
            Place::Special(name) => format!("Special workspace · {name}"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Window {
    /// The compositor's own name for it, such as `0x55d0`.
    pub address: String,
    /// What it keeps for its whole life, as other protocols know it.
    pub id: String,
    pub class: String,
    pub title: String,
    pub place: Place,
    pub monitor: String,
    /// Logical pixels from the monitor's top left.
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub floating: bool,
    pub urgent: bool,
}

/// A window as leaving the session sees it: what to ask to close, and the process behind it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Client {
    /// As [`Window::address`].
    pub address: String,
    pub class: String,
    pub title: String,
    /// Zero or less when the compositor does not know it.
    pub pid: i32,
}

/// A layer surface, such as a bar or wallpaper, as leaving the session sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layer {
    pub namespace: String,
    pub pid: i32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub monitors: Vec<Monitor>,
}

impl Snapshot {
    pub fn focused(&self) -> Option<&Monitor> {
        self.monitors.iter().find(|monitor| monitor.focused)
    }
}
