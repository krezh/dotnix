//! A failed build opened from History: its facts, the end of the build log beside nix's error, and
//! the error in the log's place when no package broke.

use molt_core::build::present::error_summary;

use super::{
    build::{card, warnings},
    failed,
    history::Failed,
    inputs::{FOOTER_H, body_h},
    parts::{copy, frame, lead, read_only, target_glyph},
    review::{FACT_GAP, SIDE_W, facts},
    view::Screen,
};
use crate::{
    components::{
        card::{GAP, RAISED_GAP, RAISED_PAD},
        code::Scroll,
        route::ROUTE_H,
    },
    features::PanelCx,
    panel::{Block, Code, CodeLine, CodeMotion, HeaderLead, Split, Views},
    theme::{CRITICAL, OVERLAY2},
    time,
    ui::INSET,
};

/// A card's title with its Copy button.
const TITLE_H: f32 = 30.0;
const NOTE_H: f32 = 20.0;
const WARNING_H: f32 = 34.0;
const ERROR_H: f32 = 260.0;

pub(super) fn lines(key: &'static str, text: &str, height: f32, follows: bool) -> Block {
    Block::Code(Code {
        heading: None,
        lines: text.lines().map(CodeLine::plain).collect(),
        wrap: true,
        copy: None,
        motion: CodeMotion::Still,
        scroll: Some(Scroll {
            key: key.into(),
            height: height.max(0.0),
            follows,
        }),
    })
}

/// Lines at the top of `height`, which the card would otherwise move to its foot when they are few.
fn filling(key: &'static str, text: &str, height: f32, follows: bool) -> Block {
    let height = height.max(0.0);
    Block::Scrolled(
        format!("{key}-room").into(),
        height,
        vec![lines(key, text, height, follows)],
    )
}

fn error(build: &Failed, text: &str, height: f32) -> Block {
    let failure = build.failure.clone();
    let room = height - 2.0 * RAISED_PAD - TITLE_H - RAISED_GAP;
    card(
        "molt-failed-error",
        "Error",
        Some(CRITICAL),
        vec![copy("Copy error", move || {
            error_summary(&failure.error).to_owned()
        })],
        vec![filling("molt-failed-error-text", text, room, false)],
        Some(height),
    )
}

fn log(build: &Failed, shown: &failed::LogCard<'_>, height: f32) -> Block {
    let failure = build.failure.clone();
    let mut room = height - 2.0 * RAISED_PAD - TITLE_H - RAISED_GAP;
    let mut blocks = Vec::new();
    if let Some(note) = &shown.note {
        room -= NOTE_H + RAISED_GAP;
        blocks.push(Block::caption(note.clone(), OVERLAY2));
    }
    blocks.push(filling("molt-failed-log-text", shown.text, room, true));
    card(
        "molt-failed-log",
        &shown.title,
        None,
        vec![copy("Copy log", move || {
            let log = failure.log.as_ref();
            log.map(|log| log.text.clone()).unwrap_or_default()
        })],
        blocks,
        Some(height),
    )
}

pub(super) fn failed(build: &Failed, screen: Screen, p: &PanelCx<'_>) -> (Views, Vec<Block>) {
    let shown = failed::opened(build, time::now());
    let mark = (target_glyph(build.failure.target), "F");
    let head = read_only(
        HeaderLead {
            title_color: Some(CRITICAL),
            ..lead(p, mark, CRITICAL, shown.overline, shown.title)
        },
        p,
    );
    let body = body_h() + FOOTER_H - ROUTE_H;
    let (width, _) = screen.size();
    let warned = shown.warnings.as_ref().map(|card| warnings(card, None));
    let (left, side) = match &shown.log {
        Some(kept) => {
            let count = shown.warnings.as_ref().map(|card| card.shown.len());
            let under = count.map_or(0.0, |count| {
                2.0 * RAISED_PAD + 24.0 + count as f32 * (WARNING_H + RAISED_GAP) + RAISED_GAP
            });
            let mut side = vec![error(build, shown.error, (body - under).max(ERROR_H))];
            side.extend(warned);
            (log(build, kept, body), side)
        }
        None => (
            error(build, shown.error, body),
            warned.into_iter().collect(),
        ),
    };
    (
        head,
        vec![
            Block::Frame(
                frame("molt-failed-facts".to_owned(), Some(ROUTE_H)),
                vec![Block::Row(FACT_GAP, facts("molt-failed", &shown.facts))],
            ),
            Block::Columns(
                Split::Lead {
                    width: width - 2.0 * INSET - GAP - SIDE_W,
                    height: body,
                },
                vec![left, Block::Scrolled("molt-failed-side".into(), body, side)],
            ),
        ],
    )
}
