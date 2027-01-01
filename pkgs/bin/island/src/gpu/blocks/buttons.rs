use super::{
    build::{Blocks, Opens, Popover},
    marks::{badged, chip},
    sizes::{BUTTON_GAP, ICON_GLYPH, PILL, ROW_RADIUS},
    surface::{control, resting, strip_surface, surface_fill},
};
use crate::{
    components::{
        actions::Actions,
        button::{ACTION_H, ACTION_W, FILL_SPRING, ICON_BUTTON, KNOB_SPRING, POP_DIP, STRIP_GLYPH},
    },
    gpu::{
        node::{self, Node, Rest, SEMIBOLD, div, glyph, moving, text},
        panel::{Easing, opener_anchor},
        widget::tinted,
    },
    math::color,
    panel::{ActionTile, Button, ButtonRow, IconButton, RowLead},
    theme::{
        ACCENT, ACCENT_TINT_ALPHA, CARD_BORDER_ALPHA, CRUST, ON_ACCENT, OVERLAY2, RED, SUBTEXT1,
        TEXT, TINT, TRACK_ALPHA, lifted,
    },
    ui::{CONTROL_H, CONTROL_RADIUS, HEADER_H, SMALL_SIZE, STRIP_PAD, TEXT_SIZE},
};

const COMPACT_GAP: f32 = 6.0;
/// A button sharing a row's width, such as one of two choices ending something.
const FILL_BUTTON_H: f32 = 34.0;
const STRIP_ICON_W: f32 = 32.0;
const STRIP_ICON_H: f32 = 28.0;
/// Beside a button's label.
const LABELLED_GLYPH: f32 = 16.0;
const STRIP_DIVIDER_ALPHA: u8 = 0x8c;
const STRIP_DIVIDER_LIGHT_ALPHA: u8 = 0x12;

impl Blocks<'_, '_> {
    fn actions(&mut self, view: Actions) -> Node {
        let tint = if view.open { ACCENT } else { SUBTEXT1 };
        let button = control(Some(resting(view.open)), CONTROL_RADIUS)
            .flex_none()
            .size(CONTROL_H)
            .color(tint)
            .children(view.glyph.map(|path| glyph(path, ICON_GLYPH, tint)))
            .anchor(opener_anchor(&view.id))
            .tip_name(view.label)
            .on_press(view.on_toggle.clone());
        {
            let rows: Vec<Node> = view
                .actions
                .into_iter()
                .map(|action| {
                    let tint = if action.danger { RED } else { TEXT };
                    control(None, CONTROL_RADIUS)
                        .h(30.0)
                        .px(8.0)
                        .justify_between()
                        .gap(12.0)
                        .text_size(SMALL_SIZE)
                        .weight(SEMIBOLD)
                        .color(tint)
                        .nowrap()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(8.0)
                                .children(action.glyph.map(|path| {
                                    glyph(path, 16.0, if action.danger { RED } else { SUBTEXT1 })
                                }))
                                .child(text(action.label)),
                        )
                        .children(action.switch.map(switch))
                        .on_click(action.on_click)
                })
                .collect();
            self.popovers.push(Popover {
                anchor: opener_anchor(&view.id),
                open: view.open,
                opens: Opens::Under,
                list: div().p(4.0).col().gap(2.0).glides().children(rows),
                on_toggle: view.on_toggle,
            });
        }
        button
    }

    pub(super) fn buttons(&mut self, mut row: ButtonRow, at: &str) -> Node {
        let menu = row.menu.take().map(|menu| self.actions(menu));
        if let Some(RowLead::Item(item, under)) =
            row.lead.take_if(|lead| matches!(lead, RowLead::Item(..)))
        {
            let under = self.all(under, at);
            let lead = self.item(*item, under, at);
            return div()
                .flex()
                .items_start()
                .gap(BUTTON_GAP)
                .child(div().flex_1().min_w(0.0).child(lead))
                .child(buttons(row))
                .children(menu);
        }
        buttons(row).when_some(menu, |row, menu| row.child(div().flex_1()).child(menu))
    }
}

/// Icon buttons in a strip of their own, each group parted from the next by a line.
pub(super) fn icon_strip(groups: Vec<Vec<IconButton>>) -> Option<Node> {
    let count = groups.len();
    let mut strip = Vec::new();
    for (index, group) in groups.into_iter().enumerate() {
        for button in group {
            strip.push(strip_icon(button));
        }
        if index + 1 < count {
            strip.push(
                div()
                    .flex_none()
                    .w(1.0)
                    .h(18.0)
                    .mx(3.0)
                    .bg(tinted(CRUST, STRIP_DIVIDER_ALPHA), 0.0)
                    .child(
                        div()
                            .absolute()
                            .top(0.0)
                            .left(1.0)
                            .w(1.0)
                            .h(18.0)
                            .bg(tinted(TINT, STRIP_DIVIDER_LIGHT_ALPHA), 0.0),
                    ),
            );
        }
    }
    (!strip.is_empty()).then(|| {
        strip_surface(div().flex_none().p(STRIP_PAD))
            .child(div().flex().items_center().gap(2.0).children(strip))
    })
}

pub(super) fn button_node(button: Button) -> Node {
    let enabled = button.enabled;
    let has_glyph = button.glyph.is_some();
    let lit = button.active && !button.toggle;
    let has_label = !has_glyph || button.labelled;
    let default_fg = if has_label { TEXT } else { SUBTEXT1 };
    let (rest, tint) = match (button.bare, lit) {
        (true, true) => (None, ACCENT),
        (true, false) => (None, default_fg),
        (false, true) => (Some(resting(true)), lifted(ACCENT)),
        (false, false) => (Some(Rest::Raised), default_fg),
    };
    let side = if button.bare { HEADER_H } else { ICON_BUTTON };
    let node = control(rest, CONTROL_RADIUS)
        .flex_none()
        .when(!has_label, |node| node.size(side))
        .when(has_label, |node| {
            node.h(CONTROL_H)
                .px(12.0)
                .gap(8.0)
                .text_size(SMALL_SIZE)
                .weight(SEMIBOLD)
        })
        .color(tint)
        .when(button.busy, |node| node.beams(true))
        .when(button.toggle, |node| node.child(switch(button.active)))
        .children(button.glyph.map(|path| {
            let size = if has_label {
                LABELLED_GLYPH
            } else {
                ICON_GLYPH
            };
            glyph(path, size, tint)
        }))
        .when(has_label, |node| {
            node.child(node::steady(button.label.clone(), button.fits.clone()))
        })
        .when(!has_label && !button.label.is_empty(), |node| {
            node.tip_name(button.label.clone())
        });
    if enabled {
        node.on_click(button.on_click)
    } else {
        node.unlit().opacity(0.5).color(OVERLAY2)
    }
}

fn switch(on: bool) -> Node {
    const TRACK_W: f32 = 32.0;
    const TRACK: f32 = 18.0;
    const KNOB_INSET: f32 = 2.0;
    let knob = TRACK - 2.0 * KNOB_INSET;
    let lit = f32::from(u8::from(on));
    let span = TRACK_W - knob - 2.0 * KNOB_INSET;
    div()
        .w(TRACK_W)
        .h(TRACK)
        .flex_none()
        .bg(tinted(TINT, TRACK_ALPHA), PILL)
        .child(div().absolute().inset(0.0).bg(color(ACCENT), PILL).eases(
            Easing::Strength,
            lit,
            KNOB_SPRING,
        ))
        .child(
            div()
                .absolute()
                .top(KNOB_INSET)
                .left(if on {
                    TRACK_W - knob - KNOB_INSET
                } else {
                    KNOB_INSET
                })
                .size(knob)
                .bg(color(TEXT), PILL)
                .eases(Easing::Shift { x: span, y: 0.0 }, lit, KNOB_SPRING),
        )
}

fn strip_icon(button: IconButton) -> Node {
    let (on, tint) = match button.color {
        Some(own) => (color(own), ON_ACCENT),
        None => (surface_fill(true), ACCENT),
    };
    let lit = f32::from(u8::from(button.active));
    let shown = button.glyph.map(|path| {
        let layer = |tint: u32, strength: f32| {
            glyph(path.clone(), STRIP_GLYPH, tint)
                .absolute()
                .left(0.0)
                .top(0.0)
                .eases(Easing::Strength, strength, FILL_SPRING)
                .eases(Easing::Pop { dip: POP_DIP }, lit, FILL_SPRING)
        };
        div()
            .size(STRIP_GLYPH)
            .child(layer(SUBTEXT1, 1.0 - lit))
            .child(layer(tint, lit))
    });
    control(None, ROW_RADIUS)
        .flex_none()
        .w(STRIP_ICON_W)
        .h(STRIP_ICON_H)
        .child(div().absolute().inset(0.0).bg(on, ROW_RADIUS).eases(
            Easing::Strength,
            lit,
            FILL_SPRING,
        ))
        .children(shown)
        .tip_name(button.label)
        .on_click(button.on_click)
}

pub(super) fn buttons(row: ButtonRow) -> Node {
    let labels = row.labels;
    buttons_shown(row, labels)
}

/// With `labels`, each button shows its label beside its glyph rather than as its tooltip.
pub(super) fn buttons_shown(mut row: ButtonRow, labels: bool) -> Node {
    let Some(lead) = row.lead.take() else {
        return button_strip(row, labels);
    };
    let lead = match lead {
        RowLead::Chip(view) => chip(view),
        RowLead::Note(words) => div()
            .min_w(0.0)
            .text_size(SMALL_SIZE)
            .color(OVERLAY2)
            .child(text(words).nowrap()),
        RowLead::Button(button) => button_strip(
            ButtonRow {
                lead: None,
                buttons: vec![button],
                compact: row.compact,
                indent: 0.0,
                menu: None,
                end: false,
                fill: false,
                labels,
            },
            labels,
        ),
        RowLead::Item(..) => div(),
    };
    div()
        .wrap()
        .items_center()
        .gap(BUTTON_GAP)
        .child(lead)
        .child(button_strip(row, labels).ml_auto())
}

fn button_strip(row: ButtonRow, labels: bool) -> Node {
    let gap = if row.compact {
        COMPACT_GAP
    } else {
        BUTTON_GAP - crate::components::button::BADGE_OVERHANG
    };
    let compact = row.compact;
    let fill = row.fill;
    let glyph_only = row.labels;
    div()
        .flex()
        .items_center()
        .when(row.end, Node::justify_end)
        .ml(row.indent)
        .gap(if fill || labels { BUTTON_GAP } else { gap })
        .children(row.buttons.into_iter().map(move |button| {
            let side = if compact { CONTROL_H } else { ICON_BUTTON };
            let labelled = labels || button.glyph.is_none();
            let glyph_color = button.color.filter(|_| glyph_only);
            let own = button.color.filter(|_| !glyph_only);
            let tint = own.unwrap_or(if labelled { TEXT } else { SUBTEXT1 });
            let lit = button.active;
            let rest = match (lit, own) {
                (true, Some(own)) => Rest::Lit(own),
                (true, None) => resting(true),
                (false, Some(own)) if labelled => Rest::Fill(tinted(own, ACCENT_TINT_ALPHA)),
                (false, _) => Rest::Raised,
            };
            let edge = own
                .filter(|_| labelled && !lit)
                .map(|own| tinted(own, CARD_BORDER_ALPHA));
            let shown = if lit {
                lifted(own.unwrap_or(ACCENT))
            } else {
                tint
            };
            let badge = button.badge.clone();
            let glyph_side = if labelled { LABELLED_GLYPH } else { ICON_GLYPH };
            let node = control(Some(rest), CONTROL_RADIUS)
                .when(!fill, Node::flex_none)
                .when(fill, |node| node.flex_1().min_w(0.0))
                .when_some(edge, |node, edge| node.outline(edge, CONTROL_RADIUS))
                .when(!labelled, |node| node.size(side))
                .when(labelled, |node| {
                    node.h(if fill { FILL_BUTTON_H } else { CONTROL_H })
                        .px(12.0)
                        .gap(if labels { 6.0 } else { 8.0 })
                        .text_size(if fill || labels {
                            TEXT_SIZE
                        } else {
                            SMALL_SIZE
                        })
                        .weight(SEMIBOLD)
                })
                .color(shown)
                .children(
                    button
                        .glyph
                        .map(|path| glyph(path, glyph_side, glyph_color.unwrap_or(shown))),
                )
                .when(labelled, |node| {
                    node.child(text(button.label.clone()).nowrap())
                })
                .when(!labelled, |node| node.tip_name(button.label.clone()))
                .when(button.busy, |node| node.beams(true));
            let node = if button.enabled {
                node.on_click(button.on_click)
            } else {
                node.unlit().opacity(0.5).color(OVERLAY2)
            };
            if compact || fill || labels {
                node
            } else {
                badged(node, badge)
            }
        }))
}

pub(super) fn action(tile: ActionTile) -> Node {
    const GLYPH: f32 = 26.0;
    const SWITCH_H: f32 = 58.0;
    const MARK: f32 = 36.0;
    const SWITCH_GLYPH: f32 = 20.0;
    let ActionTile {
        glyph: path,
        label,
        state,
        color: tint,
        armed,
        on_click,
        ..
    } = tile;
    if let Some(state) = state {
        let state_color = if armed { tint } else { OVERLAY2 };
        let glyph_color = if armed { ON_ACCENT } else { TEXT };
        let lit = f32::from(u8::from(armed));
        let mark = div()
            .flex_none()
            .size(MARK)
            .flex()
            .items_center()
            .justify_center()
            .rest(Rest::Raised, CONTROL_RADIUS)
            .child(
                div()
                    .absolute()
                    .inset(0.0)
                    .bg(color(tint), CONTROL_RADIUS)
                    .eases(Easing::Strength, lit, KNOB_SPRING),
            )
            .children(path.map(|path| glyph(path, SWITCH_GLYPH, glyph_color)));
        return control(None, CONTROL_RADIUS)
            .card(CONTROL_RADIUS)
            .h(SWITCH_H)
            .min_w(0.0)
            .justify_start()
            .px(10.0)
            .gap(11.0)
            .child(mark)
            .child(
                div()
                    .min_w(0.0)
                    .col()
                    .gap(2.0)
                    .child(
                        div()
                            .truncate()
                            .text_size(SMALL_SIZE)
                            .weight(SEMIBOLD)
                            .child(text(label)),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(11.5)
                            .color(state_color)
                            .child(moving(state)),
                    ),
            )
            .on_click(on_click);
    }
    let (rest, words, shown) = if armed {
        (Rest::Fill(color(tint)), ON_ACCENT, ON_ACCENT)
    } else {
        (Rest::Raised, TEXT, tint)
    };
    control(Some(rest), CONTROL_RADIUS)
        .w(ACTION_W)
        .h(ACTION_H)
        .flex_none()
        .col()
        .items_center()
        .justify_center()
        .gap(10.0)
        .text_size(SMALL_SIZE)
        .weight(SEMIBOLD)
        .color(words)
        .children(path.map(|path| glyph(path, GLYPH, shown)))
        .child(moving(label))
        .on_click(on_click)
}

pub(super) fn pick(tile: ActionTile) -> Node {
    const PICK_H: f32 = 72.0;
    const PICK_GLYPH: f32 = 22.0;
    const PICK_PAD: f32 = 8.0;
    let (rest, words) = if tile.armed {
        (
            Rest::Fill(tinted(tile.color, ACCENT_TINT_ALPHA)),
            tile.color,
        )
    } else {
        (Rest::Raised, TEXT)
    };
    control(Some(rest), CONTROL_RADIUS)
        .flex_1()
        .min_w(0.0)
        .h(PICK_H)
        .px(PICK_PAD)
        .col()
        .items_center()
        .justify_center()
        .gap(8.0)
        .text_size(SMALL_SIZE)
        .weight(SEMIBOLD)
        .color(words)
        .children(tile.glyph.map(|path| glyph(path, PICK_GLYPH, words)))
        .child(
            node::marquee_on_hover(tile.label)
                .w_full()
                .max_w(ACTION_W)
                .h((SMALL_SIZE * 1.4).ceil()),
        )
        .on_click(tile.on_click)
}
