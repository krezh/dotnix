//! How island shows the compositor's keybinds: a searchable browser, as a list beside a preview
//! or as a cheatsheet, opened with `island ctl toggle keybinds`.

use std::any::Any;

use super::{panel, picker::Picker, runtime, runtime::Keybinds, settings, state::State};
use crate::{
    features::{Feature, Feed, GlyphSpec, Outcome, PanelCx, Surface, settings_of},
    key::Key,
    panel::PanelView,
};

impl Feature for Keybinds {
    const NAME: &'static str = "keybinds";

    type State = State;

    type Event = ();

    fn start(feed: Feed<State>) -> Self {
        runtime::start(feed)
    }

    fn check_settings(settings: &toml::Value) -> Result<(), String> {
        settings::check(settings)
    }

    fn reload(&self, settings: Option<&toml::Value>) {
        let settings: settings::Settings = settings_of(settings);
        self.pick_view(settings.view);
    }
}

impl Surface for Keybinds {
    const GLYPHS: &'static [GlyphSpec] = &[
        ("keybinds-search", &["search"]),
        ("keybinds-list", &["list"]),
        ("keybinds-sheet", &["layout-dashboard"]),
        ("keybinds-island", &["panel-top"]),
        ("keybinds-apps", &["layout-grid"]),
        ("keybinds-windows", &["app-window"]),
        ("keybinds-focus", &["scan"]),
        ("keybinds-move", &["move"]),
        ("keybinds-workspaces", &["layers"]),
        ("keybinds-media", &["volume-2"]),
        ("keybinds-session", &["power"]),
        ("keybinds-submap", &["keyboard"]),
        ("keybinds-source", &["keyboard"]),
        ("keybinds-locked", &["lock"]),
        ("keybinds-repeats", &["repeat"]),
        ("keybinds-run", &["play"]),
        ("keybinds-copy", &["copy"]),
        ("key-volume-up", &["volume-2"]),
        ("key-volume-down", &["volume-1"]),
        ("key-mute", &["volume-x"]),
        ("key-play", &["play"]),
        ("key-previous", &["skip-back"]),
        ("key-next", &["skip-forward"]),
        ("key-brighter", &["sun"]),
        ("key-dimmer", &["sun-dim"]),
        ("key-mouse", &["mouse"]),
    ];

    const PANEL: Option<&'static str> = Some("keybinds");

    const KEYBOARD: bool = true;

    type Local = Picker;

    fn panel_opened(&self) -> Option<Box<dyn Any>> {
        self.reread();
        None
    }

    fn panel<'a>(&self, state: &State, p: &PanelCx<'a>) -> Option<PanelView> {
        panel::panel(self, state, p)
    }

    fn key(&self, state: &State, picker: &mut Picker, keystroke: &Key) -> Outcome {
        self.handle_key(state, picker, keystroke)
    }
}
