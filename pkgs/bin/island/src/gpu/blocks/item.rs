use std::rc::Rc;

use super::{
    build::Blocks,
    buttons::buttons,
    input::{input, typed},
    marks::{chip, choice, keycaps, mark},
    sizes::{PILL, ROW_RADIUS, STEPPER_H},
    surface::{control, field},
};
use crate::{
    components::{
        badge::Mark,
        item::{
            HEADLINE_H, Item, LEAD_GAP, Lead, MESSAGE_GAP, OVERLINE_H, Tint, Trail, {self},
        },
        text::BODY_LINE,
    },
    gpu::{
        accordion,
        node::{MEDIUM, Node, Rest, SEMIBOLD, div, glyph, moving, text},
        panel::{Easing, beside_anchor, frame_anchor},
        widget::tinted,
    },
    math::color,
    panel::{ButtonRow, Chip, Handler, SharedString},
    theme::{
        ACCENT, ACCENT_TINT_ALPHA, OVERLAY1, OVERLAY2, RED, SELECTED_ALPHA, SUBTEXT1, TEXT, TINT,
        lifted,
    },
    ui::{CONTROL_RADIUS, SMALL_SIZE, STRIP_PAD, TEXT_SIZE},
};

const LEAD: f32 = 40.0;
const AMOUNT_W: f32 = 40.0;
/// The tick box in a row's trail, and its mark.
const TICK_BOX: f32 = 24.0;
const TICK_MARK: f32 = 16.0;
/// Round a quiet button's words, which line up with what is over them.
const REMOVE_PAD: f32 = 10.0;
/// How much closer than a row's end is laid out a quiet button stands to what follows it, as its
/// own padding already keeps them apart.
const QUIET_CLOSER: f32 = 4.0;
const MAIN_PAD: f32 = 12.0;
/// How narrow a field in a row's trail gets when the row runs out of room.
const FIELD_MIN_W: f32 = 80.0;
const FIELD_PAD: f32 = 12.0;
const STEP_W: f32 = 26.0;
const STEP_VALUE_W: f32 = 34.0;
const STEP_RADIUS: f32 = 8.0;

impl Blocks<'_, '_> {
    /// At the end of an item or before its title; [`trail_node`] draws those that need nothing
    /// kept.
    pub(super) fn trail(&mut self, trail: Trail) -> Node {
        match trail {
            Trail::Dropdown(picker) => self.dropdown(picker),
            Trail::Check(tick) => self.tick(tick),
            Trail::Strip(filters) => {
                self.strip(filters.tabs, filters.selected, filters.on_select, false)
            }
            Trail::Input(mut view) => match view.collapsed.take() {
                Some(how) => self.collapsed(*view, how, STEPPER_H),
                None => input(*view),
            },
            other => trail_node(other),
        }
    }

    pub(in crate::gpu) fn item(&mut self, mut item: Item, under: Vec<Node>, at: &str) -> Node {
        let top = item.lead.as_ref().is_some_and(|lead| lead.top);
        let lead = item.lead.map(|lead| lead_node(lead, at));
        let collapsed = item.trail.iter().enumerate().find_map(|(at, trail)| {
            let Trail::Input(view) = trail else {
                return None;
            };
            let how = view.collapsed.as_ref()?;
            Some((at, beside_anchor(&how.id)))
        });
        let mut trail: Vec<Node> = item
            .trail
            .into_iter()
            .enumerate()
            .map(|(at, trail)| {
                let node = self.trail(trail);
                match &collapsed {
                    Some((field, key)) if at + 1 == *field => {
                        div().flex_none().anchor(key.clone()).child(node)
                    }
                    _ => node,
                }
            })
            .collect();
        // The last thing before a collapsed field that starts the trail; beside all of the item,
        // there may be more than its title.
        let last = collapsed
            .filter(|(at, _)| *at == 0 && !item.trail_beside)
            .map(|(_, key)| key);
        let (detail_last, title_last, before_last) = match last {
            Some(key) if !item.detail.is_empty() => (Some(key), None, None),
            Some(_) if !item.tinted.is_empty() => (None, None, None),
            Some(key) if !item.title.is_empty() => (None, Some(key), None),
            key => (None, None, key),
        };
        let before: Vec<Node> = std::mem::take(&mut item.before)
            .into_iter()
            .map(|trail| self.trail(trail))
            .collect();
        let min_height = item.min_height;
        let beside = item.trail_beside.then(|| {
            div()
                .flex_none()
                .flex()
                .items_center()
                .gap(8.0)
                .children(std::mem::take(&mut trail))
        });
        let tints = |overline: bool| -> Vec<Node> {
            item.tinted
                .iter()
                .filter_map(|tint| match (tint, overline) {
                    (Tint::Overline(words, tint), true) | (Tint::Title(words, tint), false) => {
                        Some(
                            div()
                                .flex_none()
                                .nowrap()
                                .when(!overline, |tint| tint.weight(SEMIBOLD))
                                .color(*tint)
                                .child(moving(words.clone())),
                        )
                    }
                    (Tint::Chip(words, tint), false) => Some(chip(Chip::new(words.clone(), *tint))),
                    _ => None,
                })
                .collect()
        };
        let labelled = item.label.is_some();
        let label = item.label.clone().map(|words| {
            div()
                .flex_none()
                .text_size(SMALL_SIZE)
                .weight(SEMIBOLD)
                .color(OVERLAY2)
                .child(text(words).nowrap())
        });
        let mono = item.title_mono;
        // Only what it holds, beside its lead.
        let untitled = item.plain && item.title.is_empty() && item.note.is_empty();
        let headline = item
            .title_size
            .map_or(HEADLINE_H, |size| HEADLINE_H.max((size * 1.3).round()));
        let column = div().flex_1().min_w(0.0).col();
        let column = match &item.overline {
            Some(overline) => column
                .gap(MESSAGE_GAP)
                .child(
                    div()
                        .h(OVERLINE_H)
                        .line(OVERLINE_H)
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(8.0)
                        .text_size(SMALL_SIZE)
                        .color(item.overline_color.unwrap_or(SUBTEXT1))
                        .child(
                            div()
                                .min_w(0.0)
                                .flex()
                                .child(div().min_w(0.0).truncate().child(moving(overline.clone())))
                                .children(tints(true)),
                        )
                        .children((!trail.is_empty()).then(|| {
                            div()
                                .flex_none()
                                .flex()
                                .items_center()
                                .gap(4.0)
                                .children(trail)
                        })),
                )
                .child(
                    div()
                        .min_w(0.0)
                        .flex()
                        .items_center()
                        .gap(6.0)
                        .child(
                            div()
                                .min_w(0.0)
                                .min_h(headline)
                                .line(headline)
                                .when(mono, Node::mono)
                                .text_size(item.title_size.unwrap_or(TEXT_SIZE))
                                .weight(SEMIBOLD)
                                .when_some(item.title_color, Node::color)
                                .when(!item.wrap, |title| title.h(headline).truncate())
                                .child(moving(item.title.clone())),
                        )
                        .children(tints(false))
                        .when(!item.detail.is_empty(), |line| {
                            line.child(
                                div()
                                    .min_w(0.0)
                                    .truncate()
                                    .text_size(SMALL_SIZE)
                                    .color(OVERLAY2)
                                    .child(moving(item.detail.clone())),
                            )
                        }),
                ),
            None => {
                let held = !before.is_empty();
                let title = div()
                    .flex_1()
                    .when(!held, |title| title.min_w(0.0))
                    .flex()
                    .gap(6.0)
                    .items_center()
                    .children(label)
                    .when(!before.is_empty(), |title| {
                        title.child(
                            div()
                                .flex_none()
                                .flex()
                                .items_center()
                                .gap(12.0)
                                .when(labelled, |before| before.pl(6.0))
                                .when_some(before_last, Node::anchor)
                                .children(before),
                        )
                    })
                    .child(
                        div()
                            .min_w(0.0)
                            .when(!item.wrap, Node::truncate)
                            .when(mono, Node::mono)
                            .when_some(item.title_size, Node::text_size)
                            .weight(if item.plain { MEDIUM } else { SEMIBOLD })
                            .when(item.plain, |title| title.line(BODY_LINE))
                            .when_some(item.title_color, Node::color)
                            .when_some(title_last, Node::anchor)
                            .child(moving(item.title.clone())),
                    )
                    .children(tints(false))
                    .when(!item.detail.is_empty(), |line| {
                        line.child(
                            div()
                                .min_w(0.0)
                                .truncate()
                                .when(item.title_first, Node::flex_1)
                                .when_some(detail_last, Node::anchor)
                                .color(OVERLAY2)
                                .child(moving(item.detail.clone())),
                        )
                    });
                let line = div()
                    .flex()
                    .items_center()
                    .gap(8.0)
                    .text_size(SMALL_SIZE)
                    .child(title)
                    .children(trail);
                let note = (!item.note.is_empty()).then(|| {
                    div()
                        .min_w(0.0)
                        .line(BODY_LINE)
                        .text_size(SMALL_SIZE)
                        .color(item.note_color.unwrap_or(OVERLAY1))
                        .when(!item.wrap, Node::truncate)
                        .child(moving(item.note.clone()))
                });
                column.gap(4.0).when(!untitled, |column| {
                    column.child(div().min_w(0.0).col().child(line).children(note))
                })
            }
        };
        div()
            .flex()
            .when(top, Node::items_start)
            .when(!top, Node::items_center)
            .gap(LEAD_GAP)
            .when_some(min_height, Node::min_h)
            .children(lead)
            .child(column.children(under))
            .children(beside)
            .named(&item.id)
    }
}

pub(super) fn lead_node(lead: Lead, at: &str) -> Node {
    let (size, fill) = lead.size.map_or((LEAD, 0.8), |size| (size, 1.0));
    let own_hover = matches!(lead.mark, Some(Mark::Drawn(..)));
    let inner = lead
        .mark
        .as_ref()
        .map(|shown| match shown {
            Mark::Glyph(path, tint) if lead.whole => glyph(path.clone(), size, *tint),
            shown => mark(shown, size, fill, at),
        })
        .map(|shown| shown.opacity(if lead.faded { 0.4 } else { 1.0 }));
    let mut node = div()
        .size(size)
        .flex_none()
        .flex()
        .items_center()
        .justify_center();
    if let Some(tint) = lead.tint {
        node = node.bg(tinted(tint, ACCENT_TINT_ALPHA), CONTROL_RADIUS);
    }
    if let Some((tint, strength)) = lead.glow.filter(|(_, strength)| *strength > 0.0) {
        let alpha = (strength.clamp(0.0, 1.0) * 96.0) as u8;
        node = node.child(
            div()
                .absolute()
                .inset(0.0)
                .bg(tinted(tint, alpha), CONTROL_RADIUS),
        );
    }
    let node = node.children(inner);
    match lead.on_click {
        Some(handler) if own_hover => node.on_click(handler),
        Some(handler) => node.hover(CONTROL_RADIUS).on_click(handler),
        None => node,
    }
}

pub(super) fn trail_node(trail: Trail) -> Node {
    match trail {
        Trail::Text(words, tint) => div()
            .flex_none()
            .min_w(AMOUNT_W)
            .flex()
            .justify_end()
            .weight(SEMIBOLD)
            .color(tint)
            .child(moving(words).nowrap()),
        Trail::Faint(words) => div()
            .flex_none()
            .color(SUBTEXT1)
            .child(moving(words).nowrap()),
        Trail::Status(words, tint) => div()
            .flex_none()
            .flex()
            .items_center()
            .gap(6.0)
            .weight(SEMIBOLD)
            .color(tint)
            .child(div().size(8.0).bg(color(tint), PILL))
            .child(moving(words).nowrap()),
        Trail::Chip(view) => chip(view),
        Trail::Keys(keys) => keycaps(keys, false),
        Trail::Dropdown(_) | Trail::Strip(_) | Trail::Check(_) => div(),
        Trail::Picks(view) => div().flex_none().child(accordion::picks(view, None)),
        Trail::Remove(label, on_click) => quiet(label, RED, on_click).mr(-REMOVE_PAD),
        Trail::Quiet(label, on_click) => quiet(label, TEXT, on_click).mr(-QUIET_CLOSER),
        Trail::Main(label, on_click) => {
            let button = control(Some(Rest::Lit(ACCENT)), ROW_RADIUS)
                .flex_none()
                .h(STEPPER_H)
                .px(MAIN_PAD)
                .text_size(SMALL_SIZE)
                .weight(SEMIBOLD)
                .color(lifted(ACCENT))
                .child(text(label).nowrap());
            match on_click {
                Some(handler) => button.on_click(handler),
                None => button.unlit().opacity(0.5),
            }
        }
        Trail::Close { group, on_click } => control(None, CONTROL_RADIUS)
            .flex_none()
            .size(OVERLINE_H)
            .color(SUBTEXT1)
            .lit(TEXT)
            .shown_in(frame_anchor(&group))
            .child(text("✕"))
            .on_click(on_click),
        Trail::Button(trail) => {
            let tint = trail.tint.unwrap_or(SUBTEXT1);
            let rest = trail
                .tint
                .map(|own| Rest::Fill(tinted(own, ACCENT_TINT_ALPHA)));
            control(rest, ROW_RADIUS)
                .flex_none()
                .h(24.0)
                .px(8.0)
                .gap(4.0)
                .text_size(SMALL_SIZE)
                .weight(SEMIBOLD)
                .color(tint)
                .when(trail.tint.is_none(), |button| button.lit(TEXT))
                .children(trail.glyph.map(|path| {
                    let turn = if trail.turned {
                        std::f32::consts::PI
                    } else {
                        0.0
                    };
                    glyph(path, 15.0, tint).eases(Easing::Turn, turn, item::TURN_SPRING)
                }))
                .children(trail.label.map(|label| moving(label).nowrap()))
                .on_click(trail.on_click)
        }
        Trail::Tick(picked, on_click) => {
            let tick = div()
                .size(TICK_BOX)
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .child(choice(picked, true, TICK_MARK));
            match on_click {
                Some(handler) => tick.hover(ROW_RADIUS).on_click(handler),
                None => tick.opacity(0.45),
            }
        }
        Trail::Stepper(stepper) => {
            let step = |words: &'static str, handler: Option<Handler>| {
                let ready = handler.is_some();
                let button = control(None, STEP_RADIUS)
                    .w(STEP_W)
                    .h_full()
                    .text_size(TEXT_SIZE)
                    .weight(SEMIBOLD)
                    .color(if ready { TEXT } else { OVERLAY1 })
                    .child(text(words));
                match handler {
                    Some(handler) => button.on_click(handler),
                    None => button.unlit(),
                }
            };
            div()
                .flex_none()
                .h(STEPPER_H)
                .p(STRIP_PAD - 1.0)
                .flex()
                .gap(2.0)
                .rest(Rest::Raised, CONTROL_RADIUS)
                .child(step("−", stepper.on_less))
                .child(
                    div()
                        .min_w(STEP_VALUE_W)
                        .px(8.0)
                        .h_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(tinted(TINT, SELECTED_ALPHA), STEP_RADIUS)
                        .text_size(SMALL_SIZE)
                        .weight(SEMIBOLD)
                        .color(TEXT)
                        .child(moving(stepper.value).nowrap()),
                )
                .child(step("+", stepper.on_more))
        }
        Trail::Field(field) => {
            let words = typed(&field.text, &field.placeholder, field.focused);
            self::field(field.focused, false)
                .w(field.width)
                .min_w(field.width.min(FIELD_MIN_W))
                .h(STEPPER_H)
                .px(FIELD_PAD)
                .flex()
                .items_center()
                .clip()
                .text_size(SMALL_SIZE)
                .color(TEXT)
                .child(words)
                .when_some(field.on_focus, Node::on_click)
        }
        Trail::Input(view) => input(*view),
        Trail::Icons(icons) => buttons(ButtonRow {
            lead: None,
            buttons: icons,
            compact: true,
            indent: 0.0,
            menu: None,
            end: false,
            fill: false,
            labels: false,
        })
        .flex_none(),
    }
}

/// Only words until the pointer is on them, which then turn to `lit`.
pub(super) fn quiet(label: SharedString, lit: u32, on_click: Handler) -> Node {
    control(None, ROW_RADIUS)
        .flex_none()
        .h(STEPPER_H)
        .px(REMOVE_PAD)
        .text_size(SMALL_SIZE)
        .weight(SEMIBOLD)
        .color(OVERLAY2)
        .lit(lit)
        .child(text(label).nowrap())
        .on_click(on_click)
}

/// Over what a click must not reach while one view passes to the next: a page leaving, or both
/// pages while what is drawn is still far from where it is clicked.
pub(super) fn settling() -> Node {
    div()
        .absolute()
        .inset(0.0)
        .blocks()
        .on_click(Rc::new(|_| {}))
}
