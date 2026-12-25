//! How island sees the AI feature: usage and Claude Code sessions, each island's view with Jelly,
//! the widget, the panel and pop-ups, `island ctl ai`, and the `island ai-hook` client.

use crate::bar_widget::BarWidget;
use std::any::Any;

use super::{
    keys,
    mascot::{self, Feeling},
    panel,
    providers::claude::hook,
    runtime::{self, Ai},
    sessions::session::Event,
    settings,
    state::State,
    view::View,
    widget,
};
use crate::{
    cli::Client,
    components::pieces::Piece,
    control::{Command, Group, Report, Row, Takes, Value, form},
    features::{
        Feature, Feed, GlyphSpec, IslandInfo, Islands, Outcome, PanelCx, Surface, WidgetCx,
    },
    key::Key,
    panel::{Mark, PanelView},
};

impl Feature for Ai {
    const NAME: &'static str = "ai";

    const CONTROLS: &'static [Command] = &[Command {
        name: "ai",
        about: "Fetch AI usage now",
        group: Group::System,
        takes: Takes::Forms {
            forms: &[form("refresh", Value::Nothing, "Fetch AI usage now")],
            bare: None,
        },
        examples: &[],
    }];

    const CLIENT: Option<Client> = Some(Client {
        name: "ai-hook",
        about: "Hand island a Claude Code hook event; Claude Code's hooks run it",
        value: "event",
        values: hook::EVENTS,
        note: Some(
            "After --, a command such as a status line gets the same input. island ai-hook plugin <dir> writes the Claude Code plugin that runs these hooks.",
        ),
    });

    type State = State;

    type Event = Event;

    fn start(feed: Feed<State, Event>) -> Self {
        runtime::start(feed)
    }

    fn check_settings(settings: &toml::Value) -> Result<(), String> {
        settings::check(settings)
    }

    fn reload(&self, settings: Option<&toml::Value>) {
        self.reload(settings);
    }

    fn command(&self, _: &State, _: &[&str]) -> Report {
        self.refresh();
        Report::did(Row::said("Fetching AI usage"))
    }

    fn client(args: &[String]) -> i32 {
        hook::client::run(args)
    }
}

impl Surface for Ai {
    const PANEL: Option<&'static str> = Some("ai");
    const POINTER: bool = true;

    const GLYPHS: &'static [GlyphSpec] = &[
        ("ai", &["sparkles"]),
        ("ai-claude", &["claude-symbolic", "claude"]),
        ("notice-ai", &["sparkles"]),
        ("ai-openai", &["openai-symbolic", "openai", "chatgpt"]),
        ("ai-antigravity", &["antigravity-symbolic", "antigravity"]),
        ("ai-google", &["google-gemini-symbolic", "google-gemini"]),
        (
            "ai-github",
            &["github-copilot-symbolic", "github-copilot", "copilot"],
        ),
        ("ai-send", &["arrow-up"]),
        ("ai-command", &["square-terminal", "terminal"]),
        ("ai-jq", &["braces"]),
        ("ai-nix", &["snowflake"]),
        ("ai-web", &["globe"]),
        ("ai-code", &["code"]),
        ("ai-search", &["search"]),
        ("ai-chat", &["message-circle"]),
        ("ai-usage", &["gauge"]),
        ("ai-refresh", &["refresh-cw"]),
        ("ai-chevron", &["chevron-right"]),
    ];

    const VIEWS: &'static [&'static str] = &["chat", "usage"];

    const KEYBOARD: bool = true;

    type Local = View;

    fn event(&self, event: Event, islands: &mut Islands<'_, View>) {
        match event {
            Event::Requests(ids) => islands.update_all(|view| view.set_pending(ids.clone())),
        }
    }

    fn sync_local(state: &State, view: &mut View, island: &IslandInfo<'_>, _animate: bool) {
        view.sync(state, island.panel_open);
    }

    const WIDGETS: &'static [&'static str] = &[Self::NAME, widget::CHAT];

    fn present(widget: &str, state: &State) -> bool {
        widget != widget::CHAT || state.away.waits()
    }

    fn widget(&self, name: &str, state: &State, w: &mut WidgetCx<'_>) -> Option<BarWidget> {
        if name == widget::CHAT {
            return widget::chat(state, w);
        }
        Some(widget::widget(self, state, w))
    }

    fn panel<'a>(&self, state: &State, p: &PanelCx<'a>) -> Option<PanelView> {
        panel::panel(self, state, p)
    }

    fn pieces<'a>(&self, state: &State, p: &PanelCx<'a>) -> Vec<Piece> {
        panel::pieces(state, p)
    }

    fn panel_opened(&self) -> Option<Box<dyn Any>> {
        Some(Box::new(self.opened()))
    }

    fn elapse(&self, view: &mut View, _hovered: bool) {
        view.settle();
    }

    fn pointer(&self, view: &mut View, over: bool) {
        if over != view.held.is_some() {
            view.held = over.then(|| self.hold(view.number.0));
        }
    }

    fn lead(&self, view: &View, mood: Option<&str>) -> Option<Mark> {
        view.pose()?;
        let feeling = mood.and_then(Feeling::named);
        Some(mascot::mark(mascot::Pose::feeling(feeling)))
    }

    fn key(&self, state: &State, view: &mut View, keystroke: &Key) -> Outcome {
        keys::key(self, state, view, keystroke)
    }
}
