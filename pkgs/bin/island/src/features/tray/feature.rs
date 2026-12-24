//! How island sees the tray: its items, each island's icons, and the widget.

use super::{
    icons::{self, Icons},
    runtime::Tray,
    settings,
    sni::TrayItem,
};
use crate::bar_widget::BarWidget;
use crate::features::{Feature, Feed, IslandInfo, Surface, WidgetCx};

impl Feature for Tray {
    const NAME: &'static str = "tray";

    type State = Vec<TrayItem>;

    type Event = ();

    fn start(feed: Feed<Vec<TrayItem>>) -> Self {
        Self::start(feed)
    }

    fn check_settings(settings: &toml::Value) -> Result<(), String> {
        settings::check(settings)
    }

    fn reload(&self, settings: Option<&toml::Value>) {
        if let Some(client) = &self.client {
            client.reload(settings);
        }
    }

    fn icons_changed(&self) {
        if let Some(client) = &self.client {
            client.reload_icons();
        }
    }
}

impl Surface for Tray {
    type Local = Icons;

    fn sync_local(items: &Vec<TrayItem>, icons: &mut Icons, _: &IslandInfo<'_>, animate: bool) {
        icons::sync(items, icons, animate);
    }

    fn widget(&self, _: &str, _: &Vec<TrayItem>, w: &mut WidgetCx<'_>) -> Option<BarWidget> {
        self.widget_view(w)
    }
}
