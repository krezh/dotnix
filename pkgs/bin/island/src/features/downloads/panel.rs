use std::rc::Rc;

use super::{
    files::Kind,
    keys,
    list::{self, Held},
    runtime::{Downloads, Request},
    state::{Download, Stage, State},
    view::View,
};
use crate::{
    components::{
        card::Look,
        rows::{Row, Rows},
        stack::{self, Card, Empty, Scroll, Stack},
    },
    features::PanelCx,
    panel::{
        Block, Button, EmptyView, FrameView, Handler, Header, HeaderLead, IconButton, InputView,
        Item, Lead, Mark, PanelView, Trail, Unfolding, Views,
    },
    theme::{ACCENT, OVERLAY1, OVERLAY2, RED},
    time,
    ui::{HEADER_H, HEADING_SIZE, TEXT_SIZE},
};

const PAD: f32 = 12.0;
const BAR_H: f32 = 5.0;
/// Between what a row says and its bar.
const BAR_GAP: f32 = 2.0;
/// The bar lies under the words, between the row's icon and its buttons.
const ICON: f32 = 40.0;
const BUTTON: f32 = 30.0;
const BUTTONS: f32 = 2.0 * BUTTON + 6.0;
const BAR_W: f32 = list::WIDTH - 2.0 * PAD - ICON - BUTTONS - 2.0 * 12.0;

fn ask(p: &PanelCx<'_>, request: fn(u64) -> Request, id: u64) -> Handler {
    p.call::<Downloads>(move |downloads| downloads.request(request(id)))
}

/// What a row can do, the first also on a click anywhere on it.
fn buttons(download: &Download, p: &PanelCx<'_>) -> (Option<Handler>, Vec<IconButton>) {
    let id = download.id;
    let button = |glyph: &str, label: &str, on_click: Handler| IconButton {
        glyph: p.glyph(glyph),
        ..IconButton::text(label.to_owned(), false, on_click)
    };
    let away = |label: &str| button("download-away", label, ask(p, Request::Remove, id));
    match &download.stage {
        Stage::Waiting | Stage::Active => {
            let pause = ask(p, Request::Pause, id);
            let shown = button("download-pause", "Pause", pause.clone());
            (Some(pause), vec![shown, away("Cancel")])
        }
        Stage::Paused => {
            let resume = ask(p, Request::Resume, id);
            let shown = button("download-resume", "Resume", resume.clone());
            (Some(resume), vec![shown, away("Cancel")])
        }
        Stage::Finished { gone, .. } => {
            let show = IconButton {
                enabled: !gone,
                ..button(
                    "download-folder",
                    "Show in folder",
                    ask(p, Request::Show, id),
                )
            };
            let open = (!gone).then(|| ask(p, Request::Open, id));
            (open, vec![show, away("Remove from the list")])
        }
        Stage::Failed(_) => {
            let retry = ask(p, Request::Retry, id);
            let shown = button("download-retry", "Try again", retry.clone());
            (Some(retry), vec![shown, away("Remove from the list")])
        }
    }
}

fn row(row: &Row<Held>, now: i64, p: &PanelCx<'_>) -> Block {
    let download = &row.body;
    let open = row.extra.value().clamp(0.0, 1.0);
    let failed = matches!(download.stage, Stage::Failed(_));
    let kind = Kind::of(&download.name);
    let tint = if failed { RED } else { kind.color() };
    let (on_click, icons) = buttons(download, p);
    let bar = if download.stage == Stage::Paused {
        OVERLAY1
    } else {
        ACCENT
    };
    let fraction = if download.is_finished() {
        1.0
    } else {
        download.fraction()
    };
    let item = Item {
        id: format!("download-{}", download.id).into(),
        lead: Some(Lead {
            mark: p.glyph(kind.glyph()).map(|glyph| Mark::Glyph(glyph, tint)),
            tint: Some(tint),
            ..Default::default()
        }),
        title: download.name.clone().into(),
        title_size: Some(TEXT_SIZE),
        note: download.line(now).into(),
        note_color: Some(if failed { RED } else { OVERLAY2 }),
        trail: vec![Trail::Icons(icons)],
        trail_beside: true,
        ..Default::default()
    };
    let progress = Block::Unfolding(Unfolding {
        width: BAR_W,
        open,
        below: BAR_GAP,
        blocks: vec![Block::Bar(BAR_H, vec![(fraction, bar)])],
        over: Vec::new(),
    });
    let frame = FrameView {
        on_click,
        min_height: Some(list::height(open)),
        ..FrameView::new(
            format!("download-row-{}", download.id),
            Look::Card { pad: PAD },
        )
    };
    Block::Frame(frame, vec![Block::Item(item, vec![progress])])
}

fn rows(state: &State, rows: &Rows<Held>, now: i64, p: &PanelCx<'_>) -> Block {
    let empty = rows.is_empty().then(|| {
        let outgoing = rows
            .rows()
            .iter()
            .map(|row| row.exit.room())
            .fold(0.0, f32::max);
        let (title, text) = if state.enabled {
            ("No downloads", "")
        } else {
            (
                "Downloads are not set up",
                "features.downloads names no command.",
            )
        };
        Empty {
            view: EmptyView::new(p.glyph("download"), title, text),
            opacity: 1.0 - outgoing,
        }
    });
    let cards = rows
        .rows()
        .iter()
        .zip(rows.drawn_y())
        .map(|(each, y)| Card {
            y,
            offset: each.exit.offset(),
            height: list::height(each.extra.value().clamp(0.0, 1.0)),
            opacity: each.alpha.value().clamp(0.0, 1.0) * each.exit.opacity(),
            behind: 0.0,
            peeks: None,
            leaving: each.leaving,
            block: row(each, now, p),
        })
        .collect();
    stack::stack(Stack {
        width: list::WIDTH,
        cards,
        height: rows.extent(),
        scroll: Some(Scroll {
            visible: rows.visible_height(),
            still: rows.full_height(),
        }),
        empty,
        glides: Some("downloads".into()),
    })
}

fn header(state: &State, p: &PanelCx<'_>) -> Header {
    let clear = Button::new(
        "Clear finished",
        p.call::<Downloads>(|downloads| downloads.request(Request::ClearFinished)),
    );
    Header::Views(Views {
        lead: Some(HeaderLead {
            mark: None,
            size: HEADER_H,
            overline: Default::default(),
            after: Vec::new(),
            title: "Downloads".into(),
            detail: state.summary().into(),
            title_size: Some(HEADING_SIZE),
            title_color: None,
            on_click: None,
            on_point: None,
        }),
        tabs: Vec::new(),
        selected: 0,
        on_select: Rc::new(|_, _| {}),
        picks: Vec::new(),
        segments: None,
        field: None,
        buttons: state.has_finished().then_some(clear).into_iter().collect(),
        icons: Vec::new(),
        passing: None,
        back: None,
        status: None,
        centered: false,
    })
}

pub(super) fn panel(state: &State, p: &PanelCx<'_>) -> Option<PanelView> {
    let view = p.local::<View>()?;
    let now = time::now();
    for after in state
        .downloads
        .iter()
        .filter_map(|download| download.next_change(now))
    {
        p.redraw_in(after);
    }
    let ready = !view.busy && !view.link.trim().is_empty();
    let field = Block::Input(InputView {
        text: view.link.clone().into(),
        placeholder: "Paste a link".into(),
        max_lines: 1,
        glyph: p.glyph("download-link"),
        send_glyph: p.glyph("download"),
        on_send: ready.then(|| p.on_local::<Downloads>(keys::submit)),
        busy: view.busy,
        focused: view.focused,
        wrong: view.wrong,
        on_focus: Some(p.on_local::<Downloads>(|_, view| view.focused = true)),
        ..Default::default()
    });
    let mut blocks = Vec::new();
    if state.enabled {
        blocks.push(field);
    }
    blocks.extend(stack::opening(
        rows(state, &view.rows, now, p),
        vec![Block::caption(view.reason.clone(), RED)],
        view.told.value(),
    ));
    Some(PanelView {
        header: header(state, p),
        blocks,
        scroll: false,
    })
}
