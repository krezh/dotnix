use super::{runtime::Launcher, state::Local};
use crate::{
    components::list::ROWS,
    features::PanelCx,
    panel::{Block, EmptyView, Header, PanelView, RowIcon, SearchRow, SearchView},
};

pub(super) fn panel(p: &PanelCx<'_>) -> Option<PanelView> {
    let local = p.local::<Local>()?;
    let search = &local.selection;
    let rows = local
        .matching()
        .enumerate()
        .skip(search.top)
        .take(ROWS + usize::from(local.fraction() > 0.0))
        .map(|(position, app)| {
            let picked = app.clone();
            SearchRow {
                name: app.name.clone().into(),
                detail: if app.generic.is_empty() {
                    &app.comment
                } else {
                    &app.generic
                }
                .clone()
                .into(),
                icon: app.icon.clone().map_or(RowIcon::None, RowIcon::Image),
                mono: false,
                section: None,
                mark: None,
                flags: Vec::new(),
                detail_mono: false,
                trail: Vec::new(),
                selected: position == search.selected,
                on_click: p.on_island::<Launcher>(move |launcher, ui| {
                    launcher.launch(&picked);
                    ui.collapse();
                }),
                on_hover: p.on_local::<Launcher>(move |_, local| local.point(position)),
            }
        })
        .collect();
    Some(PanelView {
        scroll: false,
        header: Header::None,
        blocks: vec![Block::Search(SearchView {
            glyph: p.glyph("launcher-search"),
            query: search.query.clone().into(),
            placeholder: "Search apps".into(),
            empty: EmptyView::new(
                p.glyph("launcher-search"),
                "No apps found",
                "Installed apps show here.",
            ),
            unmatched: "Try fewer letters, or another name.".into(),
            filters: None,
            rows,
            pictures: false,
            on_scroll: crate::components::search::RowScroll::Smooth {
                moving: !crate::features::Local::is_settled(local),
                offset: local.fraction(),
                by: p.on_local_with::<Launcher, _>(|_, local, (pixels, touch)| {
                    local.scroll(pixels, touch)
                }),
            },
            pointed: search.pointed,
            preview: None,
            fill: false,
            compact: false,
            list_height: None,
            status: None,
            list_width: None,
            beside: Vec::new(),
            focused: true,
            on_focus: None,
            sheet: None,
            note: None,
            segments: None,
            table: None,
        })],
    })
}
