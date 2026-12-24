//! Rows opening in place, and what they are set with: check boxes, picks and color dots.

use std::f32::consts::{FRAC_PI_4, PI};

use super::{
    blocks::{BADGE_RADIUS, Blocks, GROUP_RADIUS, PILL, ROW_RADIUS, chip, control},
    depth::Depth,
    node::{BOLD, Node, Rest, SEMIBOLD, div, glyph, moving, text},
    panel::Easing,
    widget::tinted,
};
use crate::{
    components::{
        accordion::{Accordion, HELD_INSET, Kind, Lead, Opens, Row, Unfolding},
        button::FILL_SPRING,
        heading::Heading,
        item::TURN_SPRING,
        picks::{Pick, Picks, Share},
        swatches::Swatches,
        tick::Tick,
    },
    math::color,
    panel::SharedString,
    stage::CONTENT_IN,
    theme::{ACCENT, CRUST, ON_ACCENT, OVERLAY0, OVERLAY2, SUBTEXT1, TEXT, TINT, lifted},
    ui::{CONTROL_RADIUS, SMALL_SIZE, TEXT_SIZE},
};

const ROW_H: f32 = 42.0;
const ROW_PAD: f32 = HELD_INSET;
const ROW_GAP: f32 = 10.0;
const HELD_GAP: f32 = 12.0;
/// How far blocks move as others open in their place.
const SWAP_DRIFT: f32 = 8.0;
/// Those making way are gone this far along, and the others only start to show from here.
const SWAP_AT: f32 = 0.35;
const HEADING_H: f32 = 28.0;
const HEADING_BUTTON: f32 = 26.0;
const GLYPH: f32 = 16.0;
const TICK: f32 = 20.0;
const TICK_GLYPH: f32 = 14.0;
/// How far the light under a check box reaches past it.
const TICK_REACH: f32 = 3.0;
const TAG_W: f32 = 28.0;
const TAG_H: f32 = 20.0;
const TAG_SIZE: f32 = 11.0;
const PICK_H: f32 = 28.0;
const PICK_GAP: f32 = 4.0;
const PICK_BODY: (u8, f32) = (0x13, 0.28);
const PICKED_BODY: (u8, f32) = (0x42, 0.46);
const SWATCH: f32 = 22.0;
const DOT: f32 = 14.0;
const CHOSEN_DOT: f32 = 12.0;
const GROOVE_ALPHA: u8 = 0x52;
const GROOVE_LIGHT_ALPHA: u8 = 0x0d;
const OPEN_ALPHA: u8 = 0x12;
const OPEN_FADE: f32 = 0.57;
/// What an open row holds, sunk into its card this far in from its edge.
const WELL_ALPHA: u8 = 0x4d;
const WELL_INSET: f32 = 3.0;
const WELL_TOP: f32 = 10.0;
const WELL_FOOT: f32 = 7.0;
const EMPTY_ALPHA: u8 = 0x4d;
const TAG_ALPHA: u8 = 0x61;
const TAG_FADE: f32 = 0.53;
/// How strong a closed row's chevron and a pick's detail are.
const CHEVRON_FAINT: f32 = 0.45;
const DETAIL_FAINT: f32 = 0.65;
const FIXED: f32 = 0.45;

fn layer() -> Node {
    div().absolute().inset(0.0)
}

fn strength(on: bool) -> f32 {
    f32::from(u8::from(on))
}

/// Two pixels of outline within its edge.
fn thick_ring(tint: u32, radius: f32) -> Node {
    layer().outline(color(tint), radius).child(
        div()
            .absolute()
            .inset(1.0)
            .outline(color(tint), (radius - 1.0).max(0.0)),
    )
}

/// A divider cut into its card: a dark line with a light one under it.
fn groove() -> Node {
    div()
        .h(1.0)
        .flex_none()
        .bg(tinted(CRUST, GROOVE_ALPHA), 0.0)
        .child(
            div()
                .absolute()
                .left(0.0)
                .right(0.0)
                .top(1.0)
                .h(1.0)
                .bg(tinted(TINT, GROOVE_LIGHT_ALPHA), 0.0),
        )
}

pub(super) fn picks(view: Picks) -> Node {
    let even = view.share == Share::Even;
    let line = if even {
        div().grid(view.picks.len())
    } else {
        div().wrap()
    };
    line.gap(PICK_GAP)
        .children(view.picks.into_iter().map(|each| pick(each, even)))
}

/// A control's glass with more body, how much of `tint` and how far that fades down it, so it
/// stands out from what it is sunk in.
fn pick_glass(rest: Rest, tint: u32, (alpha, fade): (u8, f32)) -> Node {
    layer()
        .rest(rest, ROW_RADIUS)
        .bg(tinted(tint, alpha), ROW_RADIUS)
        .fades_down(fade)
}

fn pick(pick: Pick, even: bool) -> Node {
    let tint = if pick.picked {
        lifted(ACCENT)
    } else {
        SUBTEXT1
    };
    control(None, ROW_RADIUS)
        .h(PICK_H)
        .px(if even { PICK_GAP } else { ROW_GAP })
        .min_w(0.0)
        .when(!even, Node::flex_none)
        .gap(6.0)
        .text_size(SMALL_SIZE)
        .weight(SEMIBOLD)
        .color(tint)
        .child(pick_glass(Rest::Raised, TINT, PICK_BODY).eases(
            Easing::Strength,
            strength(!pick.picked),
            FILL_SPRING,
        ))
        .child(pick_glass(Rest::Lit(ACCENT), ACCENT, PICKED_BODY).eases(
            Easing::Strength,
            strength(pick.picked),
            FILL_SPRING,
        ))
        .child(div().flex_none().child(text(pick.label).nowrap()))
        .when(!pick.detail.is_empty(), |line| {
            line.child(
                div()
                    .min_w(0.0)
                    .truncate()
                    .opacity(DETAIL_FAINT)
                    .child(moving(pick.detail)),
            )
        })
        .on_click(pick.on_click)
}

pub(super) fn swatches(view: Swatches) -> Node {
    let selected = view.selected;
    div()
        .flex()
        .items_center()
        .justify_between()
        .children(view.colors.into_iter().enumerate().map(|(index, each)| {
            let chosen = selected == Some(index);
            control(None, PILL)
                .flex_none()
                .size(SWATCH)
                .child(thick_ring(each.color, SWATCH / 2.0).eases(
                    Easing::Strength,
                    strength(chosen),
                    FILL_SPRING,
                ))
                .child(
                    div()
                        .size(if chosen { CHOSEN_DOT } else { DOT })
                        .bg(color(each.color), PILL)
                        .depth(Depth::Bead, PILL),
                )
                .tip(each.label)
                .on_click(each.on_click)
        }))
}

fn tag(letters: SharedString, tint: u32) -> Node {
    div()
        .w(TAG_W)
        .h(TAG_H)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .bg(tinted(tint, TAG_ALPHA), BADGE_RADIUS)
        .fades_down(TAG_FADE)
        .depth(Depth::Proud, BADGE_RADIUS)
        .text_size(TAG_SIZE)
        .weight(BOLD)
        .color(tint)
        .child(text(letters).nowrap())
}

impl Blocks<'_, '_> {
    pub(super) fn tick(&self, tick: Tick) -> Node {
        let own = tick.color.unwrap_or(ACCENT);
        let light = tick.on_click.clone().map(|handler| {
            div()
                .absolute()
                .inset(-TICK_REACH)
                .hover(BADGE_RADIUS + TICK_REACH)
                .tip(tick.label)
                .on_click(handler)
        });
        div()
            .size(TICK)
            .flex_none()
            .opacity(if light.is_some() { 1.0 } else { FIXED })
            .children(light)
            .child(
                thick_ring(tick.color.unwrap_or(OVERLAY0), BADGE_RADIUS)
                    .bg(tinted(CRUST, EMPTY_ALPHA), BADGE_RADIUS)
                    .eases(Easing::Strength, strength(!tick.on), CONTENT_IN),
            )
            .child(
                layer()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(color(own), BADGE_RADIUS)
                    .depth(Depth::Bead, BADGE_RADIUS)
                    .children(
                        self.check
                            .clone()
                            .map(|path| glyph(path, TICK_GLYPH, ON_ACCENT)),
                    )
                    .eases(Easing::Strength, strength(tick.on), CONTENT_IN),
            )
    }

    pub(super) fn heading(&self, view: Heading) -> Node {
        let add = view.add.map(|add| {
            let turn = strength(add.open) * FRAC_PI_4;
            control(None, ROW_RADIUS)
                .flex_none()
                .size(HEADING_BUTTON)
                .children(add.glyph.map(|path| {
                    glyph(path, GLYPH, SUBTEXT1).eases(Easing::Turn, turn, TURN_SPRING)
                }))
                .tip(add.label)
                .on_click(add.on_click)
        });
        let tick = view
            .tick
            .map(|tick| div().flex_none().ml(8.0).mr(ROW_PAD).child(self.tick(tick)));
        div()
            .h(HEADING_H)
            .flex_none()
            .pl(4.0)
            .flex()
            .items_center()
            .gap(4.0)
            .text_size(TEXT_SIZE)
            .weight(SEMIBOLD)
            .color(TEXT)
            .child(div().flex_1().min_w(0.0).truncate().child(text(view.title)))
            .children(view.chip.map(chip))
            .children(add)
            .children(tick)
    }

    /// `node`, `open` of its height showing from its top.
    fn unfolded(&mut self, node: Node, width: f32, open: f32) -> Node {
        let node = node.w(width).flex_none();
        let holder = div().flex_none().joins();
        if open >= 1.0 {
            return holder.child(node);
        }
        let open = open.max(0.0);
        let (_, height) = self.painting.measure(&node, Some(width));
        holder.h(height * open).clip().opacity(open).child(node)
    }

    pub(super) fn unfolding(&mut self, view: Unfolding, at: &str) -> Node {
        if !view.over.is_empty() {
            return self.swapping(view, at);
        }
        if view.open <= 0.0 {
            return div();
        }
        let held = self.all(view.blocks, at);
        let node = div().col().pb(view.below).children(held);
        self.unfolded(node, view.width, view.open)
    }

    /// The blocks opening where those over them were, its height easing between the two.
    fn swapping(&mut self, view: Unfolding, at: &str) -> Node {
        let open = view.open.clamp(0.0, 1.0);
        let width = view.width;
        let column = |blocks: Vec<Node>| {
            div()
                .w(width)
                .flex_none()
                .col()
                .gap(HELD_GAP)
                .children(blocks)
        };
        let holder = div().w(width).flex_none().joins();
        // Each keeps its place in the tree, so what it holds is not taken for new.
        if open <= 0.0 {
            let over = self.all(view.over, &format!("{at}-over"));
            return holder.child(column(over)).child(div());
        }
        let held = self.all(view.blocks, at);
        let held = column(held).pb(view.below);
        if open >= 1.0 {
            return holder.child(div()).child(held);
        }
        let over = self.all(view.over, &format!("{at}-over"));
        let over = column(over);
        let (_, from) = self.painting.measure(&over, Some(width));
        let (_, to) = self.painting.measure(&held, Some(width));
        let drift = SWAP_DRIFT.min((to - from).abs());
        let layer = |node: Node, y: f32, strength: f32, on: bool| {
            node.absolute()
                .left(0.0)
                .top(y)
                .opacity(strength.clamp(0.0, 1.0))
                .when(!on, Node::inert)
        };
        holder
            .h(from + (to - from) * open)
            .clip()
            .child(layer(over, -drift * open, 1.0 - open / SWAP_AT, open < 0.5))
            .child(layer(
                held,
                drift * (1.0 - open),
                (open - SWAP_AT) / (1.0 - SWAP_AT),
                open >= 0.5,
            ))
    }

    pub(super) fn accordion(&mut self, view: Accordion, at: &str) -> Node {
        let last = view.rows.len().saturating_sub(1);
        let width = view.width;
        let rows: Vec<Node> = view
            .rows
            .into_iter()
            .enumerate()
            .map(|(index, row)| self.accordion_row(row, width, (index == 0, index == last), at))
            .collect();
        div()
            .w(width)
            .col()
            .card(GROUP_RADIUS)
            .glides()
            .children(rows)
    }

    /// `ends` is whether it is the first of its card, and the last.
    fn accordion_row(&mut self, row: Row, width: f32, ends: (bool, bool), at: &str) -> Node {
        let at = format!("{at}-{}", row.id);
        let body = match row.kind {
            Kind::Opens(opens) => self.opens(opens, width, ends, &at),
            Kind::Line(item) => {
                let line = self.item(item, Vec::new(), &at);
                div()
                    .min_h(ROW_H)
                    .px(ROW_PAD)
                    .col()
                    .justify_center()
                    .child(line)
            }
        };
        let body = div()
            .col()
            .joins()
            .named(&row.id)
            .when(!ends.0, |body| body.child(groove()))
            .child(body);
        self.unfolded(body, width, row.shown)
    }

    fn opens(&mut self, view: Opens, width: f32, ends: (bool, bool), at: &str) -> Node {
        let open = view.open.clamp(0.0, 1.0);
        let turn = if view.up { PI } else { 0.0 };
        let chevron = self.chevron.clone().map(|path| {
            glyph(path, GLYPH, OVERLAY2)
                .eases(Easing::Turn, turn, TURN_SPRING)
                .opacity(CHEVRON_FAINT + (1.0 - CHEVRON_FAINT) * open)
        });
        let lead = view.lead.map(|lead| match lead {
            Lead::Tick(tick) => self.tick(tick),
            Lead::Tag(letters, tint) => tag(letters, tint),
        });
        let (state, tint) = view.state;
        // A long title gives way before its state does.
        let state_share = if view.chip.is_some() { 0.38 } else { 0.6 };
        let head = div()
            .h(ROW_H)
            .flex_none()
            .pl(ROW_PAD)
            .pr(ROW_GAP)
            .flex()
            .items_center()
            .gap(ROW_GAP)
            .hover(CONTROL_RADIUS)
            .on_click(view.on_click)
            .children(lead)
            .child(
                div()
                    .min_w(0.0)
                    .truncate()
                    .text_size(TEXT_SIZE)
                    .weight(SEMIBOLD)
                    .color(view.title_color.unwrap_or(TEXT))
                    .child(moving(view.title)),
            )
            .children(view.chip.map(chip))
            .child(
                div()
                    .ml_auto()
                    .flex_none()
                    .max_w_share(state_share)
                    .truncate()
                    .text_size(SMALL_SIZE)
                    .color(tint)
                    .child(moving(state)),
            )
            .children(chevron);
        // Only the card's own corners are round: past the others it runs on out of sight.
        let past = |end: bool| if end { 0.0 } else { -GROUP_RADIUS };
        let fill = layer().clip().opacity(open).child(
            div()
                .absolute()
                .left(0.0)
                .right(0.0)
                .top(past(ends.0))
                .bottom(past(ends.1))
                .bg(tinted(TINT, OPEN_ALPHA), GROUP_RADIUS)
                .fades_down(OPEN_FADE),
        );
        let held = (open > 0.0).then(|| {
            let held = self.all(view.held, at);
            let radius = GROUP_RADIUS - WELL_INSET;
            let well = div()
                .col()
                .px(ROW_PAD - WELL_INSET)
                .pt(WELL_TOP)
                .pb(WELL_FOOT)
                .gap(HELD_GAP)
                .bg(tinted(CRUST, WELL_ALPHA), radius)
                .depth(Depth::Sunken, radius)
                .children(held);
            let node = div().col().px(WELL_INSET).pb(WELL_INSET).child(well);
            self.unfolded(node, width, open)
        });
        div().col().joins().child(fill).child(head).children(held)
    }
}
