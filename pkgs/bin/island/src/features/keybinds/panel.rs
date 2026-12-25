use super::{
    entry::Entry,
    group::TABS,
    keys::Cap,
    picker::{Layout, Picker},
    runtime::Keybinds,
    settings::View,
    state::{Fault, State},
};
use crate::{
    components::list::ROWS,
    copy,
    features::PanelCx,
    panel::{
        Block, Chip, EmptyView, Filters, Handler, Header, IconButton, Keycap, Keys, PanelView,
        Preview, RowIcon, SearchPreview, SearchRow, SearchView, Segments, Sheet, SheetCard,
        SheetRow, TabLabel, Trail, on,
    },
    theme::{ACCENT, OVERLAY1, SUBTEXT1},
    units::capitalise,
};

/// The list beside the preview, wider than the clipboard's so the keys fit beside the names.
const LIST_W: f32 = 470.0;
/// A sheet shows more rows than the list.
const SHEET_H: f32 = 600.0;
const VIEWS: [View; 2] = [View::List, View::Cheatsheet];

pub(super) fn panel(keybinds: &Keybinds, state: &State, p: &PanelCx<'_>) -> Option<PanelView> {
    let picker = p.local::<Picker>()?;
    let query = &picker.selection.query;
    let matching = state.matching(query, picker.tab);
    let layout = Layout::of(&matching);
    let count = layout.count;
    let selected = picker.selection.selected.min(count.saturating_sub(1));
    let view = keybinds.view();
    let counts = state.counts(query);
    let filters = Filters {
        tabs: std::iter::once("All")
            .chain(TABS.iter().map(|group| group.tab()))
            .zip(counts)
            .map(|(label, count)| TabLabel {
                label: label.into(),
                glyph: None,
                count: Some(count.to_string().into()),
                dot: None,
                done: false,
            })
            .collect(),
        selected: picker.tab,
        on_select: p.on_local_with::<Keybinds, usize>(|_, picker, tab| picker.pick_tab(tab)),
    };
    let segments = Segments {
        labels: [("keybinds-list", "List"), ("keybinds-sheet", "Cheatsheet")]
            .into_iter()
            .map(|(glyph, label)| TabLabel {
                label: label.into(),
                glyph: p.glyph(glyph),
                count: None,
                dot: None,
                done: false,
            })
            .collect(),
        selected: VIEWS.iter().position(|shown| *shown == view).unwrap_or(0),
        on_select: p.on_local_with::<Keybinds, usize>(|keybinds, _, index| {
            keybinds.pick_view(VIEWS[index.min(VIEWS.len() - 1)]);
        }),
    };
    let (title, text) = match &state.fault {
        Some(Fault::Unsupported) => (
            "No keybinds to show",
            "Neither umbriel nor Hyprland is running.".to_owned(),
        ),
        Some(Fault::Unreadable(error)) => ("Cannot read the keybinds", capitalise(error)),
        None => ("No keybinds", "None are set here.".to_owned()),
    };
    let mut search = SearchView {
        glyph: p.glyph("keybinds-search"),
        query: query.clone().into(),
        placeholder: "Search keybinds".into(),
        empty: EmptyView::new(p.glyph("keybinds-source"), title, text),
        unmatched: "Try fewer letters, or other words.".into(),
        filters: Some(filters),
        rows: Vec::new(),
        pictures: false,
        on_scroll: {
            let layout = layout.clone();
            p.on_local_with::<Keybinds, i32>(move |_, picker, rows| picker.scroll(rows, &layout))
        },
        pointed: picker.selection.pointed,
        preview: None,
        fill: false,
        compact: false,
        list_height: None,
        status: None,
        list_width: None,
        beside: Vec::new(),
        focused: true,
        on_focus: None,
        table: None,
        note: state.source.map(|source| {
            let name = match source {
                "hyprland" => "Hyprland",
                other => other,
            };
            (p.glyph("keybinds-source"), name.into())
        }),
        segments: Some(segments),
        sheet: None,
    };
    match view {
        View::List => {
            let top = picker.selection.top.min(count.saturating_sub(ROWS));
            search.rows = matching
                .iter()
                .enumerate()
                .skip(top)
                .take(ROWS)
                .map(|(position, entry)| row(entry, position, position == selected, &layout, p))
                .collect();
            search.list_width = Some(LIST_W);
            search.preview = Some(match matching.get(selected) {
                Some(entry) => preview(entry, p),
                None => SearchPreview {
                    tag: None,
                    chips: Vec::new(),
                    detail: "".into(),
                    mark: None,
                    content: Preview::Empty,
                    buttons: Vec::new(),
                    end: Vec::new(),
                },
            });
        }
        View::Cheatsheet => {
            search.list_height = Some(SHEET_H);
            search.sheet = Some(sheet(&matching, selected, &layout, picker, p));
        }
    }
    Some(PanelView {
        scroll: false,
        header: Header::None,
        blocks: vec![Block::Search(search)],
    })
}

fn keys(caps: &[Cap], p: &PanelCx<'_>) -> Keys {
    caps.iter()
        .map(|cap| match cap {
            Cap::Held(word) => Keycap::Held((*word).into()),
            Cap::Key(word) => Keycap::Key(word.clone().into()),
            Cap::Glyph(glyph, tip) => p.glyph(glyph).map_or_else(
                || Keycap::Key((*tip).into()),
                |path| Keycap::Glyph(path, (*tip).into()),
            ),
            Cap::Labelled(glyph, words) => p.glyph(glyph).map_or_else(
                || Keycap::Key((*words).into()),
                |path| Keycap::Labelled(path, (*words).into()),
            ),
            Cap::Through => Keycap::Through,
        })
        .collect()
}

fn icon(entry: &Entry, p: &PanelCx<'_>) -> RowIcon {
    p.glyph(entry.group.glyph()).map_or(RowIcon::None, |path| {
        RowIcon::Tinted(path, entry.group.color())
    })
}

fn flags(entry: &Entry, p: &PanelCx<'_>) -> Vec<(std::path::PathBuf, u32)> {
    [
        ("keybinds-locked", entry.locked),
        ("keybinds-repeats", entry.repeats),
    ]
    .into_iter()
    .filter(|(_, on)| *on)
    .filter_map(|(glyph, _)| p.glyph(glyph))
    .map(|path| (path, OVERLAY1))
    .collect()
}

/// Does what `entry` does and gets out of the way.
fn runs(entry: &Entry, p: &PanelCx<'_>) -> Handler {
    let run = entry.run.clone();
    p.on_island::<Keybinds>(move |keybinds, ui| {
        keybinds.run(run.clone());
        ui.collapse();
    })
}

fn run_button(entry: &Entry, p: &PanelCx<'_>) -> IconButton {
    IconButton {
        glyph: p.glyph("keybinds-run"),
        color: Some(ACCENT),
        label: "Run".into(),
        active: true,
        badge: None,
        enabled: true,
        busy: false,
        on_click: runs(entry, p),
    }
}

fn row(
    entry: &Entry,
    position: usize,
    selected: bool,
    layout: &Layout,
    p: &PanelCx<'_>,
) -> SearchRow {
    let layout = layout.clone();
    SearchRow {
        name: entry.name.clone().into(),
        detail: entry.action.clone().into(),
        icon: icon(entry, p),
        mono: false,
        section: layout
            .starts_group(position)
            .then(|| entry.group.label().into()),
        mark: None,
        flags: flags(entry, p),
        detail_mono: true,
        trail: vec![Trail::Keys(keys(&entry.keys, p))],
        selected,
        on_click: runs(entry, p),
        on_hover: p.on_local::<Keybinds>(move |_, picker| picker.point(position, &layout)),
    }
}

fn yes(on: bool) -> &'static str {
    if on { "Yes" } else { "No" }
}

fn preview(entry: &Entry, p: &PanelCx<'_>) -> SearchPreview {
    let chip = |glyph: Option<&str>, label: String| Chip {
        glyph: glyph.and_then(|glyph| p.glyph(glyph)),
        label: label.into(),
        color: SUBTEXT1,
        busy: false,
        wide: false,
    };
    let mut chips = Vec::new();
    if !entry.members.is_empty() {
        chips.push(chip(None, format!("{} binds", entry.members.len())));
    }
    if entry.locked {
        chips.push(chip(
            Some("keybinds-locked"),
            "Works when locked".to_owned(),
        ));
    }
    if entry.repeats {
        chips.push(chip(Some("keybinds-repeats"), "Repeats".to_owned()));
    }
    let action = entry.action.clone();
    SearchPreview {
        tag: Some(Chip {
            glyph: p.glyph(entry.group.glyph()),
            label: entry.group.label().into(),
            color: entry.group.color(),
            busy: false,
            wide: false,
        }),
        chips,
        detail: "".into(),
        mark: None,
        content: Preview::Keys {
            keys: keys(&entry.keys, p),
            name: entry.name.clone().into(),
            values: vec![
                ("Runs".into(), entry.action.clone().into()),
                ("Repeats".into(), yes(entry.repeats).into()),
                ("When locked".into(), yes(entry.locked).into()),
            ],
            members: entry
                .members
                .iter()
                .map(|(caps, does)| (keys(caps, p), does.clone().into()))
                .collect(),
        },
        buttons: vec![
            run_button(entry, p),
            IconButton {
                glyph: p.glyph("keybinds-copy"),
                color: None,
                label: "Copy action".into(),
                active: false,
                badge: None,
                enabled: true,
                busy: false,
                on_click: on(move |_| copy::text(action.clone())),
            },
        ],
        end: Vec::new(),
    }
}

fn sheet(
    matching: &[&Entry],
    selected: usize,
    layout: &Layout,
    picker: &Picker,
    p: &PanelCx<'_>,
) -> Sheet {
    let mut cards: Vec<SheetCard> = Vec::new();
    for (position, entry) in matching.iter().enumerate() {
        if layout.starts_group(position) || cards.is_empty() {
            cards.push(SheetCard {
                title: entry.group.label().into(),
                icon: icon(entry, p),
                count: "".into(),
                rows: Vec::new(),
            });
        }
        let hover_layout = layout.clone();
        let is_selected = position == selected;
        let row = SheetRow {
            name: entry.name.clone().into(),
            flags: flags(entry, p),
            trail: vec![Trail::Keys(keys(&entry.keys, p))],
            selected: is_selected,
            line: is_selected.then(|| (entry.action.clone().into(), run_button(entry, p))),
            on_click: runs(entry, p),
            on_hover: p.on_local::<Keybinds>(move |_, picker| {
                picker.point(position, &hover_layout);
            }),
        };
        if let Some(card) = cards.last_mut() {
            card.rows.push(row);
        }
    }
    for card in &mut cards {
        card.count = card.rows.len().to_string().into();
    }
    let layout = layout.clone();
    Sheet {
        cards,
        follow: !picker.selection.pointed,
        on_scroll: p.on_local_with::<Keybinds, i32>(move |_, picker, rows| {
            picker.step(rows, &layout);
        }),
    }
}
