//! The island's own menus, such as a tray item's: they hang below the bar instead of morphing the
//! island into a panel. Only the island opens them; panels and features never use their rows.

use std::rc::Rc;

use futures::channel::oneshot;

use crate::{bar_widget::Press, picture::Picture};

pub const MAX_W: f32 = 280.0;
pub const FILLET: f32 = 10.0;

#[derive(Clone, Debug)]
pub struct MenuNode {
    pub id: i32,
    pub label: String,
    pub enabled: bool,
    pub separator: bool,
    pub toggle: Option<bool>,
    pub children: Vec<MenuNode>,
}

impl MenuNode {
    /// A menu with nothing in it yet.
    pub fn empty() -> Self {
        Self {
            id: 0,
            label: String::new(),
            enabled: true,
            separator: false,
            toggle: None,
            children: Vec::new(),
        }
    }
}

/// Asks for a menu, which comes once the app has sent it; `None` when it has none.
pub type Fetch = Rc<dyn Fn() -> oneshot::Receiver<Option<MenuNode>>>;

/// One of the pictures across the top of a menu, such as a tray app folded away. Clicking it does
/// what clicking it in the bar would; right-clicking it opens its own menu below the row.
#[derive(Clone)]
pub struct MenuIcon {
    /// The same in every frame, and the same as the bar's mark of it.
    pub key: String,
    pub label: String,
    pub picture: Picture,
    /// `None` when a click opens its menu instead.
    pub activate: Option<Rc<dyn Fn()>>,
    pub entries: Option<Fetch>,
    pub pick: Rc<dyn Fn(i32)>,
    /// With no `entries`, has the app show a menu of its own, as right-clicking it in the bar
    /// would, given where on the bar the icon is.
    pub own_menu: Option<Press>,
}
