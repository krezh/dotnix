//! Molt's History, as island keeps it: the saved builds by target and day on the left, filtered by
//! a package they changed, the picked one's closure, services and warnings on the right, and
//! opening it read-only in the review.

use molt_core::build::{Target, flow::AfterBuild};

use super::{
    history::Unread,
    inputs::{FOOTER_H, body_h, row},
    parts::{frame, hue, views},
    review::{ink, titled},
    runtime::Molt,
    saved::{self, History, HistoryView, Msg, Shelf, Side},
    view::{Focus, Screen, View},
};
use crate::{
    components::{
        card::{RAISED_GAP, RAISED_PAD},
        empty::EmptyAction,
        table::Line,
    },
    features::PanelCx,
    panel::{
        Block, Cell, Chip, Column, EmptyView, Field, Filters, HeaderLead, HeaderStatus, IconButton,
        Item, Mark, Split, TabLabel, Table, TableRow, Trail, Views, Width,
    },
    theme::{ACCENT, LAVENDER, OVERLAY2, SUBTEXT1, TEXT, YELLOW},
    time,
    ui::{BLOCK_GAP, DISPLAY_SIZE},
};

const LEAD: f32 = 36.0;
const SIDE_W: f32 = 380.0;
const TOOLBAR_H: f32 = 36.0;
const FILTER_W: f32 = 220.0;

fn header(overline: String, status: Option<(&str, String)>, p: &PanelCx<'_>) -> Views {
    let mut head = views(
        Some(HeaderLead {
            mark: p
                .glyph("molt-history")
                .map_or(Mark::Letter("H".into(), LAVENDER), |path| {
                    Mark::Glyph(path, LAVENDER)
                }),
            size: LEAD,
            overline: overline.into(),
            title: "History".into(),
            title_color: None,
            on_click: None,
            on_point: None,
        }),
        Some(p.on_local::<Molt>(|_, view: &mut View| view.open(Screen::Home))),
        p,
    );
    head.status = status.map(|(text, figure)| HeaderStatus {
        text: text.to_owned().into(),
        figure: Some(figure.into()),
        color: OVERLAY2,
        busy: false,
    });
    head
}

/// The whole body as one card with nothing in it but what to do.
fn empty(view: EmptyView) -> Vec<Block> {
    let height = body_h() + BLOCK_GAP + FOOTER_H;
    vec![Block::Frame(
        frame("molt-history-empty".to_owned(), Some(height)),
        vec![Block::Empty(EmptyView {
            height: Some(height - 2.0 * RAISED_PAD),
            ..view
        })],
    )]
}

fn list(shown: &HistoryView, height: f32, view: &View, p: &PanelCx<'_>) -> Block {
    let tabs = Filters {
        tabs: shown
            .tabs
            .iter()
            .map(|(_, name, count)| TabLabel {
                label: (*name).into(),
                glyph: None,
                count: Some(count.to_string().into()),
                dot: None,
            })
            .collect(),
        selected: shown.tab,
        on_select: {
            let targets: Vec<Option<Target>> =
                shown.tabs.iter().map(|(target, _, _)| *target).collect();
            p.on_local_with::<Molt, usize>(move |molt, _, tab| {
                molt.history(Msg::Tab(targets.get(tab).copied().flatten()));
            })
        },
    };
    let toolbar = Block::Item(
        Item {
            id: "molt-history-toolbar".into(),
            before: vec![Trail::Strip(tabs)],
            title: "".into(),
            trail: vec![Trail::Field(Field {
                text: shown.query.clone().into(),
                placeholder: shown.placeholder.into(),
                width: FILTER_W,
                focused: view.focus == Focus::Filter,
                on_focus: Some(p.on_local::<Molt>(|_, view: &mut View| view.focus = Focus::Filter)),
                folded: None,
            })],
            ..Default::default()
        },
        Vec::new(),
    );
    let room = height - 2.0 * RAISED_PAD - TOOLBAR_H - RAISED_GAP;
    let listed = match shown.nothing {
        Some(nothing) => Block::Empty(EmptyView {
            glyph: None,
            tint: None,
            title: nothing.into(),
            text: "".into(),
            action: None,
            height: Some(room.max(0.0)),
        }),
        None => {
            let mut rows = Vec::new();
            for group in &shown.groups {
                rows.push(TableRow::Heading(Chip::new(group.heading, OVERLAY2)));
                for each in &group.rows {
                    let index = each.index;
                    let (delta, part) = &each.delta;
                    rows.push(TableRow::Line(Line {
                        cells: vec![
                            Cell::Stacked(each.ago.clone().into(), each.at.clone().into()),
                            Cell::text(each.target, TEXT),
                            Cell::Parts(
                                each.changes
                                    .iter()
                                    .map(|(words, tint)| (words.clone().into(), hue(*tint)))
                                    .collect(),
                                false,
                            ),
                            Cell::strong(delta.clone(), ink(*part)),
                        ],
                        selected: each.picked,
                        on_click: Some(p.call(move |molt: &Molt| molt.history(Msg::Pick(index)))),
                        ..Line::default()
                    }));
                }
            }
            let [built, target, changes, closure] = shown.columns;
            Block::Table(Table {
                columns: vec![
                    Column {
                        title: built.into(),
                        width: Width::Fixed(150.0),
                        end: false,
                    },
                    Column {
                        title: target.into(),
                        width: Width::Fixed(110.0),
                        end: false,
                    },
                    Column {
                        title: changes.into(),
                        width: Width::Share(1.0),
                        end: false,
                    },
                    Column {
                        title: closure.into(),
                        width: Width::Fixed(90.0),
                        end: true,
                    },
                ],
                rows,
            })
        }
    };
    Block::Frame(
        frame("molt-history-list".to_owned(), Some(height)),
        vec![
            toolbar,
            Block::Scrolled("molt-history-rows".into(), room.max(0.0), vec![listed]),
        ],
    )
}

fn side(side: &Side) -> Vec<Block> {
    let (delta, part) = &side.delta;
    let mut closure = vec![Block::Item(
        Item {
            id: "molt-history-delta".into(),
            title: delta.clone().into(),
            title_size: Some(DISPLAY_SIZE),
            title_color: Some(ink(*part)),
            ..Default::default()
        },
        side.range
            .iter()
            .map(|range| Block::caption(range.clone(), SUBTEXT1))
            .collect(),
    )];
    for (name, value, mono) in &side.facts {
        closure.push(Block::Item(
            Item {
                id: format!("molt-history-closure-{name}").into(),
                title: (*name).into(),
                title_color: Some(SUBTEXT1),
                trail: vec![if *mono {
                    Trail::Faint(value.clone().into())
                } else {
                    Trail::Text(value.clone().into(), TEXT)
                }],
                ..Default::default()
            },
            Vec::new(),
        ));
    }
    if let Some(gone) = side.gone {
        closure.push(Block::caption(gone, YELLOW));
    }
    let mut services: Vec<Block> = side
        .services
        .iter()
        .map(|line| {
            Block::Item(
                Item {
                    id: format!("molt-history-services-{}", line.action).into(),
                    title: "".into(),
                    before: vec![Trail::Chip(Chip::new(line.action, hue(line.hue)))],
                    ..Default::default()
                },
                vec![Block::caption(line.units.clone(), OVERLAY2)],
            )
        })
        .collect();
    if let Some(none) = &side.no_services {
        services.push(Block::caption(none.clone(), OVERLAY2));
    }
    let mut cards = vec![
        titled(
            "molt-history-closure",
            "Closure".to_owned(),
            None,
            Vec::new(),
            closure,
        ),
        titled(
            "molt-history-services",
            "Services".to_owned(),
            None,
            Vec::new(),
            services,
        ),
    ];
    if let Some((title, words)) = &side.warnings {
        cards.push(titled(
            "molt-history-warnings",
            title.clone(),
            Some(YELLOW),
            Vec::new(),
            vec![Block::caption(*words, OVERLAY2)],
        ));
    }
    cards
}

pub(super) fn history(
    history: Option<&History>,
    view: &View,
    p: &PanelCx<'_>,
) -> (Views, Vec<Block>) {
    let Some(history) = history else {
        return (
            header(String::new(), None, p),
            vec![Block::note("Reading saved builds…")],
        );
    };
    let host = history.host.clone();
    match &history.shelf {
        Shelf::Reading => (
            header(host, None, p),
            vec![Block::note("Reading saved builds…")],
        ),
        Shelf::Unread(Unread::Failed(error)) => {
            (header(host, None, p), vec![Block::note(error.clone())])
        }
        Shelf::Unread(Unread::Locked) => (
            header(host, None, p),
            empty(EmptyView {
                glyph: p.glyph("molt-locked"),
                tint: Some(YELLOW),
                title: "The keyring is locked".into(),
                text: "Saved builds are kept in island's encrypted database. Unlock the keyring \
                       to read them."
                    .into(),
                action: Some(EmptyAction {
                    label: "Unlock".into(),
                    glyph: None,
                    on_click: p.call(|molt: &Molt| molt.unlock()),
                }),
                height: None,
            }),
        ),
        Shelf::Read(builds) if builds.is_empty() => (
            header(host, None, p),
            empty(EmptyView {
                glyph: p.glyph("molt-history"),
                tint: Some(LAVENDER),
                title: "No saved builds yet".into(),
                text: "Each build you finish in Molt is kept here, newest first, so you can look \
                       at what it changed later."
                    .into(),
                action: Some(EmptyAction {
                    label: "Build NixOS".into(),
                    glyph: None,
                    on_click: p.on_local::<Molt>(|molt, view: &mut View| {
                        view.open(Screen::Build(Target::NixOs));
                        molt.start_build(Target::NixOs, AfterBuild::Review);
                    }),
                }),
                height: None,
            }),
        ),
        Shelf::Read(_) => {
            let shown = saved::view(history, time::now());
            let body = body_h();
            let (width, _) = Screen::History.size();
            let list_w = width - 2.0 * crate::ui::INSET - crate::components::card::GAP - SIDE_W;
            let open = IconButton {
                glyph: None,
                color: Some(ACCENT),
                label: shown.open.into(),
                active: true,
                badge: None,
                enabled: shown.side.is_some(),
                busy: false,
                on_click: p.on_local::<Molt>(|molt, view: &mut View| {
                    molt.history(Msg::Open);
                    view.open(Screen::Saved);
                }),
            };
            let column = shown.side.as_ref().map(side).unwrap_or_default();
            (
                header(shown.overline.clone(), shown.status.clone(), p),
                vec![
                    Block::Columns(
                        Split::Lead {
                            width: list_w,
                            height: body,
                        },
                        vec![
                            list(&shown, body, view, p),
                            Block::Scrolled("molt-history-side".into(), body, column),
                        ],
                    ),
                    row(vec![open], None),
                ],
            )
        }
    }
}

/// Opens History from its card on Home, reading the saved builds afresh.
pub(super) fn opens(p: &PanelCx<'_>) -> crate::panel::Handler {
    p.on_local::<Molt>(|molt, view: &mut View| {
        view.open(Screen::History);
        molt.read_history();
    })
}
