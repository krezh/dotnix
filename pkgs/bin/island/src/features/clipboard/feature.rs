//! How island sees the clipboard: its history, the widget, the picker panel and its keys, and
//! `island ctl clipboard clear`.

use super::{
    commands, panel, picker::Picker, runtime, runtime::Clipboard, settings::Settings, state::State,
    widget,
};
use crate::bar_widget::BarWidget;
use crate::{
    control::{Command, Report},
    features::{Feature, Feed, GlyphSpec, Outcome, PanelCx, Reads, Surface, WidgetCx, reads},
    key::Key,
    panel::PanelView,
};

impl Feature for Clipboard {
    const NAME: &'static str = "clipboard";

    const CONTROLS: &'static [Command] = commands::CONTROLS;

    type State = State;

    type Event = ();

    const SETTINGS: Reads = reads::<Settings>;

    fn start(feed: Feed<State>) -> Self {
        runtime::start(feed)
    }

    fn reload(&self, settings: Option<&toml::Value>) {
        self.reload(settings);
    }

    fn command(&self, _: &State, args: &[&str]) -> Report {
        self.handle_command(args)
    }
}

impl Surface for Clipboard {
    const GLYPHS: &'static [GlyphSpec] = super::details::GLYPHS;

    const PANEL: Option<&'static str> = Some("clipboard");

    const KEYBOARD: bool = true;

    type Local = Picker;

    fn widget(&self, _: &str, state: &State, w: &mut WidgetCx<'_>) -> Option<BarWidget> {
        widget::widget(state, w)
    }

    fn panel<'a>(&self, state: &State, p: &PanelCx<'a>) -> Option<PanelView> {
        panel::panel(state, p)
    }

    fn key(&self, state: &State, picker: &mut Picker, keystroke: &Key) -> Outcome {
        self.handle_key(state, picker, keystroke)
    }
}
