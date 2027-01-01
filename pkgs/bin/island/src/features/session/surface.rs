use super::{Session, local, local::Exit, state::State};
use crate::{
    bar_widget::BarWidget,
    features::{GlyphSpec, IslandInfo, PanelCx, Surface, WidgetCx},
    panel::{ActionTile, Block, Header, PanelView},
    sys,
    theme::{GREEN, LAVENDER, TEXT},
    tooltip::{Row, Tooltip},
    units::{Label, next_change, span},
};

/// How long the computer has been on, such as `3d 4h`.
fn uptime(redraw: impl FnOnce(std::time::Duration)) -> Option<String> {
    let up = sys::uptime()?;
    redraw(next_change(Label::Span, up));
    Some(span(up.as_secs()))
}

impl Surface for Session {
    const GLYPHS: &'static [GlyphSpec] = &[
        ("session-lock", &["lock"]),
        ("session-logout", &["log-out"]),
        ("session-suspend", &["moon"]),
        ("session-hibernate", &["snowflake"]),
        ("session-reboot", &["rotate-ccw"]),
        ("session-shutdown", &["power"]),
    ];

    const PANEL: Option<&'static str> = Some("session");

    type Local = Exit;

    fn sync_local(state: &State, exit: &mut Exit, _: &IslandInfo<'_>, animate: bool) {
        local::sync(state, exit, animate);
    }

    fn widget(&self, _: &str, _: &State, w: &mut WidgetCx<'_>) -> Option<BarWidget> {
        let glyph = w.glyph("session-shutdown");
        let tip = uptime(|after| w.redraw_in(after)).map_or_else(
            || Tooltip::named("Session"),
            |up| Tooltip::fact(Row::new("Uptime", GREEN, up)),
        );
        Some(
            w.base()
                .tooltip(tip.glyph(glyph, LAVENDER))
                .glyph(glyph, TEXT)
                .on_click(w.toggle(Self::panel_handle())),
        )
    }

    fn panel<'a>(&self, state: &State, p: &PanelCx<'a>) -> Option<PanelView> {
        let armed = state.armed;
        let tiles = self
            .settings
            .get()
            .actions
            .iter()
            .map(|&action| ActionTile {
                glyph: p.glyph(&format!("session-{}", action.word())),
                label: action.label().into(),
                state: None,
                color: action.color(),
                armed: armed == Some(action),
                on_click: p.on_island::<Self>(move |session, ui| {
                    if session.press(action) && !action.ends_session() {
                        ui.collapse();
                    }
                }),
            })
            .collect();
        let note = match armed {
            Some(action) => format!("Click {} again to confirm", action.label()),
            None => uptime(|after| p.redraw_in(after))
                .map(|up| format!("Up {up}"))
                .unwrap_or_default(),
        };
        Some(PanelView {
            scroll: false,
            header: Header::None,
            blocks: vec![Block::Actions(tiles), Block::note(note)],
        })
    }

    fn popup<'a>(&self, state: &State, p: &PanelCx<'a>) -> Option<PanelView> {
        self.exit_view(state.leaving.as_ref()?, p)
    }
}
