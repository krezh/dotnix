//! How island sees downloads: a droplet while something downloads, a panel listing them, and
//! `island download`. aria2-next does the downloading, run only while there is something to.

use std::any::Any;

use super::{
    commands, keys, notices, panel,
    runtime::{Downloads, Request},
    settings::Settings,
    state::State,
    view::View,
    widget,
};
use crate::{
    bar_widget::BarWidget,
    cli::Client,
    control::{Command, Reply, Row},
    features::{
        Feature, Feed, GlyphSpec, IslandInfo, Outcome, PanelCx, Reads, Surface, WidgetCx,
        parse_settings,
    },
    key::Key,
    panel::{Mark, PanelView},
};

impl Feature for Downloads {
    const NAME: &'static str = "downloads";

    type State = State;

    type Event = ();

    const SETTINGS: Reads = |section| parse_settings::<Settings>(section)?.check();

    const CONTROLS: &'static [Command] = commands::CONTROLS;

    const CLIENT: Option<Client> = Some(commands::CLIENT);

    fn start(feed: Feed<State>) -> Self {
        Downloads::start(feed)
    }

    fn reload(&self, settings: Option<&toml::Value>) {
        self.reload(settings);
    }

    fn reply(&self, state: &State, args: &[&str]) -> Reply {
        self.handle(state, args)
    }

    fn status(&self, state: &State) -> Vec<Row> {
        commands::status(state)
    }

    fn client(args: &[String]) -> i32 {
        commands::client(args)
    }
}

impl Surface for Downloads {
    const GLYPHS: &'static [GlyphSpec] = &[
        ("download", &["download"]),
        ("download-link", &["link"]),
        ("download-disc", &["disc"]),
        ("download-archive", &["archive"]),
        ("download-film", &["film"]),
        ("download-file", &["file-text"]),
        ("download-pause", &["pause"]),
        ("download-resume", &["play"]),
        ("download-away", &["x"]),
        ("download-folder", &["folder-open"]),
        ("download-retry", &["rotate-cw"]),
        ("notice-downloads", &["download"]),
    ];

    const PANEL: Option<&'static str> = Some("downloads");

    const STAYS_OPEN: bool = true;

    const KEYBOARD: bool = true;

    type Local = View;

    fn sync_local(state: &State, view: &mut View, island: &IslandInfo<'_>, animate: bool) {
        view.sync(state, animate && island.panel_open);
    }

    fn present(_: &str, state: &State) -> bool {
        state.is_under_way()
    }

    fn widget(&self, _: &str, state: &State, w: &mut WidgetCx<'_>) -> Option<BarWidget> {
        widget::widget(state, w)
    }

    fn panel_opened(&self) -> Option<Box<dyn Any>> {
        self.request(Request::Look);
        Some(Box::new(self.watch()))
    }

    fn panel<'a>(&self, state: &State, p: &PanelCx<'a>) -> Option<PanelView> {
        panel::panel(state, p)
    }

    fn lead(&self, _: &View, mood: Option<&str>) -> Option<Mark> {
        notices::mark(mood?)
    }

    fn key(&self, _: &State, view: &mut View, key: &Key) -> Outcome {
        keys::key(self, view, key)
    }
}
