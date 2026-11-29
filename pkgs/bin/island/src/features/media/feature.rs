//! How island sees media: the players and the track followed, the widget and visualizer, the
//! panel, and `island ctl media`.

use std::{any::Any, time::Duration};

use super::{
    commands,
    motion::Motion,
    mpris::Players,
    runtime::Media,
    suggest,
    widget::{self, MEDIA, VISUALIZER},
};
use crate::bar_widget::BarWidget;
use crate::{
    control::{Command, Report, Row},
    features::{Feature, Feed, GlyphSpec, IslandInfo, PanelCx, Suggestion, Surface, WidgetCx},
    panel::PanelView,
};

/// The playhead moves at least this often while the panel is open. Each spectrum redraws the panel
/// as it arrives, about every `TICK`, so this waits longer and comes due only when none does, such
/// as when the player sounds on another output.
const REFRESH: Duration =
    Duration::from_nanos(crate::components::marquee::TICK.as_nanos() as u64 * 3 / 2);

impl Feature for Media {
    const NAME: &'static str = "media";

    const CONTROLS: &'static [Command] = commands::CONTROLS;

    type State = Players;

    type Event = ();

    fn start(feed: Feed<Players>) -> Self {
        Self::start(feed)
    }

    fn command(&self, players: &Players, args: &[&str]) -> Report {
        commands::run(self, players.current(), args)
    }

    fn status(&self, players: &Players) -> Vec<Row> {
        vec![commands::row(players.current())]
    }

    fn suggestion(&self, players: &Players) -> Option<Suggestion> {
        suggest::playing(players.current()?)
    }
}

impl Surface for Media {
    const GLYPHS: &'static [GlyphSpec] = &[
        ("tab-media", &["music"]),
        ("stream", &["radio"]),
        ("play", &["play"]),
        ("pause", &["pause"]),
        ("next", &["skip-forward"]),
        ("previous", &["skip-back"]),
        ("shuffle", &["shuffle"]),
        ("repeat", &["repeat"]),
    ];

    const WIDGETS: &'static [&'static str] = &[MEDIA, VISUALIZER];

    const LIVE: &'static [&'static str] = &[VISUALIZER];

    const PANEL: Option<&'static str> = Some("media");

    const TAB: Option<(&'static str, u8)> = Some(("Media", 2));

    const PANEL_REFRESH: Option<Duration> = Some(REFRESH);

    type Local = Motion;

    fn sync_local(players: &Players, motion: &mut Motion, _: &IslandInfo<'_>, animate: bool) {
        motion.sync(players, animate);
    }

    fn present(widget: &str, players: &Players) -> bool {
        widget::present(widget, players.current())
    }

    fn rest_width(widget: &str, spacing: f32) -> f32 {
        widget::rest_width(widget, spacing)
    }

    fn widget(&self, widget: &str, players: &Players, w: &mut WidgetCx<'_>) -> Option<BarWidget> {
        widget::widget(widget, players.current(), w)
    }

    fn glow<'a>(players: &'a Players, live: &'a [f32]) -> Option<&'a [f32]> {
        widget::glow(players.current(), live)
    }

    fn pointer(&self, motion: &mut Motion, over: bool) {
        if !over {
            motion.point(None);
        }
    }

    fn panel_opened(&self) -> Option<Box<dyn Any>> {
        Some(Box::new(self.watch()))
    }

    fn panel<'a>(&self, players: &Players, p: &PanelCx<'a>) -> Option<PanelView> {
        self.panel_view(players, p)
    }
}
