//! How island sees the launcher: its apps, its panel, and the keys typed into it.

use std::{any::Any, path::PathBuf};

use super::{
    panel, runtime,
    runtime::Launcher,
    settings::Settings,
    state::{Apps, Local},
};
use crate::{
    features::{Feature, Feed, GlyphSpec, IslandInfo, Outcome, PanelCx, Reads, Surface, reads},
    key::Key,
    panel::PanelView,
};

impl Feature for Launcher {
    const NAME: &'static str = "launcher";

    type State = Apps;

    type Event = ();

    const SETTINGS: Reads = reads::<Settings>;

    fn start(feed: Feed<Apps>) -> Self {
        runtime::start(feed)
    }

    fn reload(&self, settings: Option<&toml::Value>) {
        self.settings.set(settings);
    }

    fn icons_changed(&self) {
        self.refresh();
    }
}

impl Surface for Launcher {
    const GLYPHS: &'static [GlyphSpec] = &[("launcher-search", &["search"])];

    const PANEL: Option<&'static str> = Some("launcher");

    const KEYBOARD: bool = true;

    type Local = Local;

    fn sync_local(apps: &Apps, local: &mut Local, _: &IslandInfo<'_>, _: bool) {
        local.sync(apps);
    }

    fn panel_opened(&self) -> Option<Box<dyn Any>> {
        self.refresh();
        None
    }

    fn panel<'a>(&self, _: &Apps, p: &PanelCx<'a>) -> Option<PanelView> {
        panel::panel(p)
    }

    fn row_icons(apps: &Apps) -> Vec<PathBuf> {
        apps.icons()
    }

    fn key(&self, _: &Apps, local: &mut Local, keystroke: &Key) -> Outcome {
        self.handle_key(local, keystroke)
    }
}
