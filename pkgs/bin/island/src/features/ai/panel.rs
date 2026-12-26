use std::time::Duration;

use super::{
    Ai, chat,
    mascot::jelly,
    providers::usage::{format, overview},
    sessions::asking,
    state::State,
    view::{Tab, View},
};
use crate::{
    components::pieces::{Piece, WIDEST},
    features::PanelCx,
    panel::{Block, Button, Header, PanelView, Passing, TabLabel, Views},
    time,
};

fn usage(ai: &Ai, state: &State, view: &View, p: &PanelCx<'_>) -> (Vec<Button>, Vec<Block>) {
    let settings = ai.settings.get();
    let buttons = vec![
        Button::new(
            if state.refreshing {
                "Refreshing…"
            } else {
                "Refresh"
            },
            p.call(Ai::refresh),
        )
        .glyph(p.glyph("ai-refresh"))
        .bare()
        .active(state.refreshing)
        .enabled(!settings.sources.is_empty() && !state.refreshing),
    ];
    let now = time::now_ms();
    if let Some(after) = format::usage_next_change(&settings.sources, state, now) {
        p.redraw_in(after);
    }
    (buttons, overview::blocks(ai, state, view, p, now))
}

fn tab_view(
    ai: &Ai,
    state: &State,
    view: &View,
    tab: Tab,
    p: &PanelCx<'_>,
) -> (Vec<Button>, Vec<Block>) {
    match tab {
        Tab::Chat => chat::panel(ai, state, view, p),
        Tab::Usage => usage(ai, state, view, p),
    }
}

fn tab_index(tab: Tab) -> usize {
    Tab::ALL.iter().position(|known| *known == tab).unwrap_or(0)
}

pub(super) fn panel(ai: &Ai, state: &State, p: &PanelCx<'_>) -> Option<PanelView> {
    let view = p.local::<View>()?;
    let (buttons, blocks) = tab_view(ai, state, view, view.tab, p);
    let passing = view.passing.from.map(|from| Passing {
        blocks: tab_view(ai, state, view, from, p).1,
        at: view.passing.at.value().clamp(0.0, 1.0),
        rightwards: tab_index(view.tab) > tab_index(from),
        width: view.passing.width.clone(),
        grow: None,
        views: None,
    });
    Some(PanelView {
        scroll: view.tab == Tab::Chat,
        header: Header::Views(Views {
            lead: jelly::lead(ai, state, view, p),
            tabs: Tab::ALL
                .iter()
                .map(|tab| TabLabel {
                    label: tab.label().into(),
                    glyph: p.glyph(tab.glyph()),
                    count: None,
                    dot: None,
                    done: false,
                })
                .collect(),
            selected: tab_index(view.tab),
            on_select: p.on_local_with::<Ai, usize>(|_, view, index| {
                view.pick_tab(Tab::ALL[index.min(Tab::ALL.len() - 1)]);
            }),
            picks: if view.tab == Tab::Chat {
                chat::picks(state, view, p)
            } else {
                Vec::new()
            },
            segments: None,
            field: None,
            buttons,
            icons: Vec::new(),
            passing,
            back: None,
            status: None,
            centered: false,
        }),
        blocks,
    })
}

/// The requests waiting on you, oldest on top, each until it is answered or runs out of time.
pub(super) fn pieces(state: &State, p: &PanelCx<'_>) -> Vec<Piece> {
    let Some(view) = p.local::<View>() else {
        return Vec::new();
    };
    let now = time::now_ms();
    if let Some(ms) = state
        .requests
        .iter()
        .filter_map(|request| format::next_ago_ms(request.received_at, now))
        .min()
    {
        p.redraw_in(Duration::from_millis(ms));
    }
    state
        .requests
        .iter()
        .map(|request| {
            let id = format!("ai-request-{}", request.id);
            Piece {
                width: Some(WIDEST),
                ..Piece::filled(id, asking::frame(request, view, p, state.hold))
            }
        })
        .collect()
}
