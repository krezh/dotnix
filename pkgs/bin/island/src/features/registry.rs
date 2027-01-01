//! Every feature, listed once; what island asks of all of them goes through this list.

use std::time::Duration;

use tracing::debug;

use crate::{cli::Client, control::Command};

use super::{
    Arrivals, Feature, Features, GlyphSpec, Surface, ai, audio, bluetooth, brightness, caffeine,
    clipboard, clock, controller, disk, downloads, feature::widgets_of, gotify, headset, idle,
    instance::start_one, keybinds, launcher, media, molt, network, notifications, power, reminders,
    session, switcher, system, tray, which_key, workspaces, zowie,
};

macro_rules! features {
    ($($feature:ty),* $(,)?) => {
        pub const NAMES: &[&str] = &[$(<$feature as Feature>::NAME),*];

        pub fn widget_names() -> Vec<&'static str> {
            let mut names = Vec::new();
            $(names.extend(widgets_of::<$feature>());)*
            names
        }

        pub fn owner(widget: &str) -> Option<&'static str> {
            $(
                if widgets_of::<$feature>().any(|name| name == widget) {
                    return Some(<$feature as Feature>::NAME);
                }
            )*
            None
        }

        pub fn panel_refresh(feature: &str) -> Option<Duration> {
            $(
                if <$feature as Feature>::NAME == feature {
                    return <$feature as Surface>::PANEL_REFRESH;
                }
            )*
            None
        }

        pub fn panel_size(feature: &str) -> Option<(f32, f32)> {
            $(
                if <$feature as Feature>::NAME == feature {
                    return <$feature as Surface>::PANEL_SIZE;
                }
            )*
            None
        }

        pub fn stays_open(feature: &str) -> bool {
            $(
                if <$feature as Feature>::NAME == feature {
                    return <$feature as Surface>::STAYS_OPEN;
                }
            )*
            false
        }

        pub fn check_settings(section: &str, settings: &toml::Value) -> Result<(), String> {
            $(
                if <$feature as Feature>::NAME == section {
                    return <$feature as Feature>::SETTINGS(settings).map_err(|error| format!("[features.{section}]: {error}"));
                }
            )*
            Err(format!("unknown section [features.{section}]"))
        }

        pub fn glyphs() -> Vec<GlyphSpec> {
            let mut all = Vec::new();
            $(all.extend_from_slice(<$feature as Surface>::GLYPHS);)*
            all
        }

        pub fn panel_named(panel: &str) -> Option<&'static str> {
            $(
                if <$feature as Surface>::PANEL == Some(panel) {
                    return Some(<$feature as Feature>::NAME);
                }
            )*
            None
        }

        pub fn keyboard(feature: &str) -> bool {
            $(
                if <$feature as Feature>::NAME == feature {
                    return <$feature as Surface>::KEYBOARD;
                }
            )*
            false
        }

        /// The views the panel named `panel` can be opened on.
        pub fn views(panel: &str) -> &'static [&'static str] {
            $(
                if <$feature as Surface>::PANEL == Some(panel) {
                    return <$feature as Surface>::VIEWS;
                }
            )*
            &[]
        }

        /// Whether the panel named `panel` takes views named in its settings.
        pub fn named_views(panel: &str) -> bool {
            $(
                if <$feature as Surface>::PANEL == Some(panel) {
                    return <$feature as Surface>::NAMED_VIEWS;
                }
            )*
            false
        }

        pub fn panel_of(feature: &str) -> Option<&'static str> {
            $(
                if <$feature as Feature>::NAME == feature {
                    return <$feature as Surface>::PANEL;
                }
            )*
            None
        }

        /// Feature, title and place among the tabs.
        pub fn tabs() -> Vec<(&'static str, &'static str, u8)> {
            let mut tabs = Vec::new();
            $(
                if let Some((title, order)) = <$feature as Surface>::TAB {
                    tabs.push((<$feature as Feature>::NAME, title, order));
                }
            )*
            tabs
        }

        /// Feature, title and place among the dashboard's views.
        pub fn dashboard_tabs() -> Vec<(&'static str, &'static str, u8)> {
            let mut views = Vec::new();
            $(
                if let Some((title, order)) = <$feature as Surface>::DASHBOARD_TAB {
                    views.push((<$feature as Feature>::NAME, title, order));
                }
            )*
            views
        }

        /// Every feature's `island ctl` commands, each with the feature that answers it.
        pub fn controls() -> Vec<(&'static str, &'static Command)> {
            let mut all = Vec::new();
            $(all.extend(<$feature as Feature>::CONTROLS.iter().map(|command| (<$feature as Feature>::NAME, command)));)*
            all
        }

        /// The panels features have, in the order they are listed.
        pub fn panels() -> Vec<&'static str> {
            let mut all = Vec::new();
            $(all.extend(<$feature as Surface>::PANEL);)*
            all
        }

        /// The client of the feature whose `CLIENT` is named `word`.
        pub fn client(word: &str) -> Option<fn(&[String]) -> i32> {
            $(
                if <$feature as Feature>::CLIENT.is_some_and(|client| client.name == word) {
                    return Some(<$feature as Feature>::client);
                }
            )*
            None
        }

        pub fn clients() -> Vec<Client> {
            let mut all = Vec::new();
            $(all.extend(<$feature as Feature>::CLIENT);)*
            all
        }

        /// The features `wanted` needs, those among `running` as they are and the missing ones
        /// started, with what the new ones send; `None` when they are the ones running. One left
        /// out stops once nothing holds it. Features with a panel or commands run even without a
        /// wanted widget, since they can be reached without one.
        pub fn fit(running: &Features, wanted: impl Fn(&'static str) -> bool, settings: &toml::Table) -> Option<(Features, Arrivals)> {
            let mut all = Vec::new();
            let mut changed = false;
            let mut arrivals = Arrivals::new();
            $(
                let name = <$feature as Feature>::NAME;
                let needed = <$feature as Surface>::PANEL.is_some()
                    || !<$feature as Feature>::CONTROLS.is_empty()
                    || widgets_of::<$feature>().any(&wanted);
                match running.shared(name) {
                    Some(feature) if needed => all.push(feature),
                    Some(_) => {
                        debug!(feature = name, "feature stopped");
                        changed = true;
                    }
                    None if needed => {
                        all.push(start_one::<$feature>(settings.get(name).cloned(), &mut arrivals));
                        changed = true;
                    }
                    None => {}
                }
            )*
            changed.then(|| (running.replaced_by(all), arrivals))
        }
    };
}

features![
    clock::Clock,
    notifications::Notifications,
    reminders::Reminders,
    workspaces::Workspaces,
    tray::Tray,
    caffeine::Caffeine,
    idle::Idle,
    molt::Molt,
    downloads::Downloads,
    ai::Ai,
    headset::Headset,
    zowie::Zowie,
    controller::Controller,
    audio::Audio,
    network::Network,
    bluetooth::Bluetooth,
    brightness::Brightness,
    media::Media,
    session::Session,
    clipboard::Clipboard,
    launcher::Launcher,
    which_key::WhichKey,
    keybinds::Keybinds,
    switcher::Switcher,
    gotify::Gotify,
    system::System,
    disk::Disk,
    power::Power,
];
