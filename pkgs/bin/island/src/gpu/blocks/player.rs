use std::{path::PathBuf, rc::Rc};

use super::{build::Blocks, sizes::PILL, slider::slider, surface::control};
use crate::{
    bar::tabs_width,
    components::{
        card::{self},
        player::{Cover, PlayerView, Stopped, Toggle},
        tabs::TabLabel,
    },
    gpu::{
        node::{
            BOLD, MEDIUM, Node, Rest, SEMIBOLD, div, glyph, moving, text, {self},
        },
        widget::tinted,
    },
    math::{color, mixed},
    panel::{Handler, SharedString},
    theme::{
        ACCENT_TINT_ALPHA, CONTROL_ALPHA, GREEN, ON_ACCENT, OVERLAY0, OVERLAY2, RED, SUBTEXT1,
        TEXT, TINT,
    },
    ui::{CARD_PAD, FIGURE_SIZE, PANEL_RADIUS, SMALL_SIZE, TEXT_SIZE},
};

/// A shuffle or repeat button's side.
const TOGGLE: f32 = 34.0;
const PLAYER_OFF_ALPHA: u8 = 0x0d;
const PLAYER_OFF_OPACITY: f32 = 0.45;
const PLAYER_ON_ALPHA: u8 = 0x29;

impl Blocks<'_, '_> {
    /// As wide as the tab strip over it makes the panel, so it sits evenly in it. Laid out by
    /// hand from its motion, as the card folds into a row and tracks are dealt on.
    pub(super) fn player(&mut self, view: PlayerView) -> Node {
        const ART: f32 = 136.0;
        const ROW_ART: f32 = 48.0;
        const ROW_H: f32 = 64.0;
        const ROW_PAD: f32 = 8.0;
        const ROW_GAP: f32 = 6.0;
        const ROW_RISE: f32 = 10.0;
        const CAPTION_H: f32 = 24.0;
        const ART_GAP: f32 = 16.0;
        const ROW_ART_GAP: f32 = 12.0;
        const ROW_END: f32 = 60.0;
        const SEEK_TOP: f32 = CARD_PAD + ART + 20.0;
        const SEEK_H: f32 = 64.0;
        const TIMES_TOP: f32 = SEEK_TOP + SEEK_H + 8.0;
        const TIMES_H: f32 = 20.0;
        const CONTROLS_MID: f32 = TIMES_TOP + TIMES_H + 12.0 + 24.0;
        const CARD_H: f32 = CONTROLS_MID + 24.0 + CARD_PAD;
        const SWITCH_H: f32 = crate::components::tabs::STRIP_H;
        const TITLE_TOP: f32 = CARD_PAD + (ART - 111.0) / 2.0 + SWITCH_H + 8.0;
        const ROW_TITLE_TOP: f32 = 14.0;
        const GLOW_ALPHA: f32 = 140.0;
        const PAUSED_GLOW_ALPHA: f32 = 64.0;
        const ART_GLOW_ALPHA: f32 = 140.0;
        const PAUSED_ART: f32 = 0.8;
        const DOT: f32 = 8.0;
        const REGULAR: u16 = 400;
        /// The new cover comes in from this far to the side, turned this far.
        const DEAL_FROM: f32 = 120.0;
        const DEAL_TURN: f32 = 8.0;
        /// Each text line slides this far, the next starting this much later.
        const LINE_SLIDE: f32 = 24.0;
        const LINE_STAGGER: f32 = 0.06;
        const BADGE_DOT: f32 = 6.0;
        const BADGE_SIZE: f32 = 12.0;
        const BADGE_ALPHA: f32 = 36.0;
        const GAP: f32 = 12.0;
        let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
        let width = card::Size::Large.width().max(tabs_width().ceil());
        use crate::theme::mix;
        let fold = view.fold.clamp(0.0, 1.0);
        let live = view.live.clamp(0.0, 1.0);
        let lit = view.lit.clamp(0.0, 1.0);
        let tint = view.tint;
        /// Below this a part is gone, and is left out so nothing unseen answers the pointer.
        const GONE: f32 = 0.01;
        let card_h = lerp(CARD_H, ROW_H, fold);
        let caption_h = CAPTION_H * fold;
        let open = 1.0 - fold;
        let art_side = lerp(ART, ROW_ART, fold);
        let art_at = lerp(CARD_PAD, ROW_PAD, fold);
        let art_radius = lerp(PANEL_RADIUS, 10.0, fold);
        let meta_x = art_at + art_side + lerp(ART_GAP, ROW_ART_GAP, fold);
        let meta_w = width - meta_x - lerp(CARD_PAD, ROW_END, fold);
        let alpha = |share: f32| (share.clamp(0.0, 1.0) * 255.0).round() as u8;

        let dealt = view.leaving.is_some();
        let swap = view.swap.clamp(0.0, 1.0);
        let dir = view.dir;
        let mut covers = Vec::new();
        if let Some(leaving) = &view.leaving {
            let side = art_side * (1.0 - 0.1 * swap);
            covers.push(
                cover(leaving.cover.clone(), tint, side, art_radius, side * 0.32)
                    .absolute()
                    .left(art_at + (art_side - side) / 2.0)
                    .top(art_at + (art_side - side) / 2.0)
                    .opacity((1.0 - swap) * lerp(PAUSED_ART, 1.0, lit)),
            );
        }
        let incoming = if dealt { 1.0 - swap } else { 0.0 };
        covers.push(
            cover(
                view.cover.clone(),
                tint,
                art_side,
                art_radius,
                art_side * 0.32,
            )
            .absolute()
            .left(art_at + dir * DEAL_FROM * incoming)
            .top(art_at)
            .casts(art_radius)
            .glows(
                tinted(tint, alpha(ART_GLOW_ALPHA / 255.0 * lit * open)),
                art_radius,
            )
            .turned((dir * DEAL_TURN * incoming).to_radians())
            .opacity(lerp(PAUSED_ART, 1.0, lit)),
        );

        let leaving = view.leaving;
        let line = |words: SharedString,
                    old: Option<SharedString>,
                    index: usize,
                    top: f32,
                    size: f32,
                    weight: u16,
                    tone: u32| {
            let height = (size * 1.3).ceil();
            let holder = div()
                .absolute()
                .left(meta_x)
                .top(top)
                .w(meta_w)
                .h(height)
                .clip()
                .text_size(size)
                .weight(weight)
                .color(tone);
            match old.filter(|_| swap < 1.0) {
                Some(old) => {
                    let share = ((swap - index as f32 * LINE_STAGGER) / (1.0 - 2.0 * LINE_STAGGER))
                        .clamp(0.0, 1.0);
                    holder
                        .child(
                            div()
                                .absolute()
                                .top(0.0)
                                .left(-dir * LINE_SLIDE * share)
                                .opacity(1.0 - (share * 1.6).min(1.0))
                                .child(text(old).nowrap()),
                        )
                        .child(
                            div()
                                .absolute()
                                .top(0.0)
                                .left(dir * LINE_SLIDE * (1.0 - share))
                                .opacity((share * 1.4).min(1.0))
                                .child(text(words).nowrap()),
                        )
                }
                None => holder.child(moving(words).nowrap()),
            }
        };
        let (old_title, old_artist, old_album) = match leaving {
            Some(leaving) => (
                Some(leaving.title),
                Some(leaving.artist),
                Some(leaving.album),
            ),
            None => (None, None, None),
        };
        let title_top = lerp(TITLE_TOP, ROW_TITLE_TOP, fold);
        let title_size = lerp(FIGURE_SIZE, TEXT_SIZE, fold);
        let artist_top = title_top + (title_size * 1.3).ceil();
        let artist_size = lerp(TEXT_SIZE, SMALL_SIZE, fold);
        let lines = [
            line(
                view.title,
                old_title,
                0,
                title_top,
                title_size,
                if fold > 0.5 { MEDIUM } else { SEMIBOLD },
                TEXT,
            ),
            line(
                view.artist,
                old_artist,
                1,
                artist_top,
                artist_size,
                if fold > 0.5 { REGULAR } else { MEDIUM },
                SUBTEXT1,
            ),
            line(
                view.album,
                old_album,
                2,
                artist_top + (artist_size * 1.3).ceil() + 2.0,
                SMALL_SIZE,
                REGULAR,
                OVERLAY2,
            )
            .opacity(open),
        ];

        let header = if view.players.len() > 1 {
            let labels = view
                .players
                .into_iter()
                .map(|player| TabLabel {
                    label: player.name,
                    glyph: None,
                    count: None,
                    dot: Some(mix(OVERLAY0, GREEN, player.lit)),
                    done: false,
                })
                .collect();
            let pick = view.on_follow.unwrap_or_else(|| Rc::new(|_, _| {}));
            div()
                .absolute()
                .top(lerp(CARD_PAD, ROW_PAD, fold))
                .right(CARD_PAD)
                .h(SWITCH_H)
                .flex()
                .items_center()
                .opacity(open)
                .child(self.strip(labels, view.followed, pick, false))
        } else {
            div()
                .absolute()
                .top(lerp(CARD_PAD, ROW_PAD, fold))
                .left(meta_x)
                .h(SWITCH_H)
                .flex()
                .items_center()
                .gap(6.0)
                .opacity(open)
                .text_size(SMALL_SIZE)
                .weight(REGULAR)
                .color(SUBTEXT1)
                .child(
                    div()
                        .size(DOT)
                        .flex_none()
                        .bg(color(mix(OVERLAY0, GREEN, lit)), PILL),
                )
                .child(moving(view.source).nowrap())
        };

        let seek = div()
            .absolute()
            .left(CARD_PAD)
            .top(SEEK_TOP)
            .w(width - 2.0 * CARD_PAD)
            .opacity(open)
            .child(slider(view.seek));
        let badge = div()
            .absolute()
            .left(0.0)
            .top(0.0)
            .h(TIMES_H)
            .flex()
            .items_center()
            .gap(6.0 * live)
            .px(8.0 * live)
            .bg(tinted(RED, alpha(BADGE_ALPHA / 255.0 * live)), PILL)
            .text_size(BADGE_SIZE)
            .weight(SEMIBOLD)
            .color(mix(SUBTEXT1, RED, live))
            .child(
                div()
                    .size(BADGE_DOT * live)
                    .flex_none()
                    .bg(color(RED), PILL),
            )
            .child(moving(view.badge).nowrap());
        let times = div()
            .absolute()
            .left(CARD_PAD)
            .top(TIMES_TOP)
            .w(width - 2.0 * CARD_PAD)
            .h(TIMES_H)
            .opacity(open)
            .text_size(SMALL_SIZE)
            .weight(REGULAR)
            .color(SUBTEXT1)
            .child(badge)
            .child(
                div()
                    .absolute()
                    .left(0.0)
                    .top(0.0)
                    .h(TIMES_H)
                    .flex()
                    .items_center()
                    .child(moving(view.start).nowrap()),
            )
            .child(
                div()
                    .absolute()
                    .right(0.0)
                    .top(0.0)
                    .h(TIMES_H)
                    .flex()
                    .items_center()
                    .child(moving(view.end).nowrap()),
            );

        let shown = |toggled: &Option<Toggle>| if toggled.is_some() { 1.0 - live } else { 0.0 };
        let (shuffle_w, repeat_w) = (TOGGLE * shown(&view.shuffle), TOGGLE * shown(&view.repeat));
        let gap_by = |side: f32| GAP * (side / TOGGLE);
        let total = shuffle_w
            + gap_by(shuffle_w)
            + 38.0
            + GAP
            + 48.0
            + GAP
            + 38.0
            + gap_by(repeat_w)
            + repeat_w;
        let mut x = (width - total) / 2.0;
        let mut controls = Vec::new();
        let placed = |node: Node, x: f32, side: f32| {
            node.absolute()
                .left(x)
                .top(CONTROLS_MID - side / 2.0)
                .opacity(open)
        };
        if let Some(toggled) = view.shuffle {
            controls.push(placed(toggle(toggled, tint, shuffle_w), x, shuffle_w));
        }
        x += shuffle_w + gap_by(shuffle_w);
        controls.push(placed(
            round(view.previous, 38.0, None, TEXT, view.on_previous),
            x,
            38.0,
        ));
        x += 38.0 + GAP;
        let play_x = x;
        x += 48.0 + GAP;
        controls.push(placed(
            round(view.next, 38.0, None, TEXT, view.on_next),
            x,
            38.0,
        ));
        x += 38.0 + gap_by(repeat_w);
        if let Some(toggled) = view.repeat {
            controls.push(placed(toggle(toggled, tint, repeat_w), x, repeat_w));
        }
        let play_side = lerp(48.0, 36.0, fold);
        let play_mid = (
            lerp(play_x + 24.0, width - ROW_PAD - 18.0, fold),
            lerp(CONTROLS_MID, ROW_H / 2.0, fold),
        );
        let glyph_tint = mix(ON_ACCENT, TEXT, fold);
        let fill = mixed(color(tint), tinted(TINT, CONTROL_ALPHA / 4), fold);
        let play = control(Some(Rest::Fill(fill)), PILL)
            .absolute()
            .left(play_mid.0 - play_side / 2.0)
            .top(play_mid.1 - play_side / 2.0)
            .size(play_side)
            .child(play_glyph(
                view.paused,
                (play_side * 0.42).round(),
                glyph_tint,
            ))
            .on_click(view.on_play);

        let wash = lerp(PAUSED_GLOW_ALPHA, GLOW_ALPHA, lit) / 255.0 * open;
        let card = div()
            .absolute()
            .left(0.0)
            .top(caption_h)
            .w(width)
            .h(card_h)
            .clip()
            .card(lerp(PANEL_RADIUS, 12.0, fold))
            .wash(tinted(tint, alpha(wash)), PANEL_RADIUS)
            .children((open > GONE).then_some(header))
            .children(lines)
            .children((open > GONE).then_some(seek))
            .children((open > GONE).then_some(times))
            .children(controls.into_iter().filter(|_| open > GONE))
            .children(covers)
            .child(play);
        let caption = div()
            .absolute()
            .left(0.0)
            .top(0.0)
            .w(width)
            .h(caption_h)
            .clip()
            .opacity(fold)
            .text_size(SMALL_SIZE)
            .color(SUBTEXT1)
            .child(text(view.caption).nowrap());
        let rows_top = caption_h + card_h + ROW_GAP;
        let count = view.stopped.len() as f32;
        let rows = view
            .stopped
            .into_iter()
            .filter(|_| fold > GONE)
            .enumerate()
            .map(|(index, row)| {
                stopped_row(row)
                    .absolute()
                    .left(0.0)
                    .w(width)
                    .top(rows_top + index as f32 * (ROW_H + ROW_GAP) + ROW_RISE * open)
                    .opacity(fold)
            });
        div()
            .w(width)
            .h(caption_h + card_h + count * (ROW_H + ROW_GAP) * fold)
            .child(caption)
            .child(card)
            .children(rows)
    }
}

/// The cover, or its glyph on its tint.
pub(super) fn cover(cover: Cover, tint: u32, side: f32, radius: f32, glyph_side: f32) -> Node {
    let tile = div()
        .size(side)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .clip();
    match cover.art {
        Some(path) => tile.child(
            node::picture(crate::picture::Picture::File(path), side)
                .cover()
                .rounded(radius),
        ),
        None => tile
            .bg(tinted(tint, ACCENT_TINT_ALPHA), radius)
            .children(cover.glyph.map(|path| glyph(path, glyph_side, tint))),
    }
}

/// A round transport button: raised glass, filled with `fill` instead, or dim without an action.
fn round(
    path: Option<PathBuf>,
    size: f32,
    fill: Option<u32>,
    tint: u32,
    action: Option<Handler>,
) -> Node {
    const GLYPH_SHARE: f32 = 0.42;
    let mark = path.map(|path| glyph(path, (size * GLYPH_SHARE).round(), tint));
    match action {
        Some(action) => control(
            Some(fill.map_or(Rest::Raised, |fill| Rest::Fill(color(fill)))),
            PILL,
        )
        .size(size)
        .flex_none()
        .children(mark)
        .on_click(action),
        None => div()
            .size(size)
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .bg(tinted(TINT, PLAYER_OFF_ALPHA), PILL)
            .children(mark.map(|mark| mark.opacity(PLAYER_OFF_OPACITY))),
    }
}

/// `side` across, shrinking with it; its tint easing in as it turns on, and its corner mark
/// growing out of the glyph's corner.
pub(super) fn toggle(toggle: Toggle, tint: u32, side: f32) -> Node {
    const CORNER_SIZE: f32 = 9.0;
    let share = (side / TOGGLE).clamp(0.0, 1.0);
    let on = toggle.on.clamp(0.0, 1.0);
    let mark = crate::theme::mix(TEXT, tint, on);
    let alpha = (f32::from(PLAYER_ON_ALPHA) * on).round() as u8;
    let corner = toggle
        .corner
        .filter(|(_, grown)| *grown > 0.01)
        .map(|(words, grown)| {
            div()
                .absolute()
                .right(6.0 * share)
                .bottom(4.0 * share)
                .text_size(CORNER_SIZE * grown * share)
                .weight(BOLD)
                .color(tint)
                .opacity(grown)
                .child(text(words).nowrap())
        });
    control(Some(Rest::Raised), PILL)
        .size(side)
        .flex_none()
        .child(div().absolute().inset(0.0).bg(tinted(tint, alpha), PILL))
        .children(toggle.glyph.map(|path| glyph(path, 16.0 * share, mark)))
        .children(corner)
        .tip_name(toggle.label)
        .on_click(toggle.on_click)
}

/// The play button's mark: two bars at `paused` 0, folding into a triangle at 1.
fn play_glyph(paused: f32, side: f32, tint: u32) -> Node {
    use crate::drawing::{Drawing, Shape};
    let paused = paused.clamp(0.0, 1.0);
    let scale = side / 24.0;
    let fold = |bars: [(f32, f32); 4], triangle: [(f32, f32); 4]| {
        bars.iter()
            .zip(triangle)
            .map(|(&(ax, ay), (bx, by))| {
                (
                    (ax + (bx - ax) * paused) * scale,
                    (ay + (by - ay) * paused) * scale,
                )
            })
            .collect::<Vec<_>>()
    };
    let fill = color(tint);
    let halves = [
        fold(
            [(6.0, 4.0), (10.0, 4.0), (10.0, 20.0), (6.0, 20.0)],
            [(7.0, 4.0), (12.5, 7.6), (12.5, 16.4), (7.0, 20.0)],
        ),
        fold(
            [(14.0, 4.0), (18.0, 4.0), (18.0, 20.0), (14.0, 20.0)],
            [(12.5, 7.6), (20.0, 12.0), (20.0, 12.0), (12.5, 16.4)],
        ),
    ];
    node::drawing(
        "player-play",
        Drawing {
            side,
            shapes: halves
                .into_iter()
                .map(|points| Shape::Fill {
                    points,
                    color: fill,
                })
                .collect(),
        },
    )
}

fn stopped_row(row: Stopped) -> Node {
    const COVER: f32 = 48.0;
    const COVER_RADIUS: f32 = 10.0;
    const ROW_PAD: f32 = 8.0;
    const ROW_GAP: f32 = 12.0;
    const ROW_CORNER: f32 = 12.0;
    div()
        .flex()
        .items_center()
        .gap(ROW_GAP)
        .p(ROW_PAD)
        .card(ROW_CORNER)
        .named(&row.id)
        .child(cover(row.cover, row.tint, COVER, COVER_RADIUS, 22.0))
        .child(
            div()
                .flex_1()
                .min_w(0.0)
                .col()
                .child(
                    div()
                        .text_size(TEXT_SIZE)
                        .weight(MEDIUM)
                        .truncate()
                        .child(text(row.title)),
                )
                .child(
                    div()
                        .text_size(SMALL_SIZE)
                        .color(SUBTEXT1)
                        .truncate()
                        .child(text(row.detail)),
                ),
        )
        .child(round(row.play, 36.0, None, TEXT, Some(row.on_play)))
}
