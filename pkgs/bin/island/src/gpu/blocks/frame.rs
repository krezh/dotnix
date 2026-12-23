use super::sizes::{ROW_RADIUS, WASH_ALPHA};
use crate::{
    components::card::{
        FrameView, Look, RAISED_GAP, RAISED_PAD, {self},
    },
    gpu::{
        depth::Depth,
        node::{self, Node, div},
        panel::{Countdown, Easing, frame_anchor},
        widget::tinted,
    },
    math::color,
    stage::CONTENT_IN,
    theme::{CARD_ALPHA, CRITICAL, SELECTED_ALPHA, SOLID_CARDS, SURFACE1, TINT},
    ui::{CONTROL_RADIUS, PANEL_RADIUS, STRIP_PAD},
};

const URGENT_ALPHA: u8 = 0xb3;
/// A card holding a group of controls or rows.
pub(in crate::gpu) const GROUP_RADIUS: f32 = ROW_RADIUS + STRIP_PAD;

pub(super) fn frame(view: FrameView, children: Vec<Node>) -> Node {
    let motion = view.motion;
    let FrameView {
        id,
        look,
        on_click,
        on_dismiss,
        on_hover,
        countdown,
        selected,
        shown_height,
        min_height,
        ..
    } = view;
    let chosen = tinted(TINT, SELECTED_ALPHA);
    let lit = f32::from(u8::from(selected));
    let row_pad = match look {
        Look::Row { pad } => Some(pad),
        _ => None,
    };
    let node = match look {
        Look::Group { pad, gap } => div()
            .p(pad)
            .col()
            .gap(gap)
            .card(GROUP_RADIUS)
            .children(children),
        Look::Inset | Look::Plain | Look::Washed(_) | Look::Row { .. } => div()
            .when_some(row_pad, |node, pad| {
                node.px(pad)
                    .py(2.0)
                    .justify_center()
                    .when_some(min_height, Node::min_h)
            })
            .when(row_pad.is_none(), |node| node.p(8.0))
            .col()
            .gap(6.0)
            .when(matches!(look, Look::Inset), |node| {
                node.bg(tinted(SURFACE1, CARD_ALPHA), CONTROL_RADIUS)
            })
            .when_some(
                match look {
                    Look::Washed(tint) => Some(tint),
                    _ => None,
                },
                |node, tint| node.bg(tinted(tint, WASH_ALPHA), CONTROL_RADIUS),
            )
            .child(
                div()
                    .absolute()
                    .inset(0.0)
                    .bg(chosen, CONTROL_RADIUS)
                    .eases(Easing::Strength, lit, CONTENT_IN),
            )
            .when(on_click.is_some() && !selected, |node| {
                node.child(div().absolute().inset(0.0).hover(CONTROL_RADIUS))
            })
            .children(children),
        Look::Raised { urgent } | Look::Solid { urgent, .. } => {
            let shape = || {
                div()
                    .absolute()
                    .left(0.0)
                    .top(0.0)
                    .w_full()
                    .when_some(shown_height, Node::h)
                    .when(shown_height.is_none(), Node::h_full)
            };
            let hover_at = shape;
            let tint = shape()
                .bg(chosen, PANEL_RADIUS)
                .eases(Easing::Strength, lit, CONTENT_IN);
            let surface = match look {
                Look::Solid { behind, .. } => {
                    let (fill, edge) = SOLID_CARDS[behind.min(SOLID_CARDS.len() - 1)];
                    let card = Depth::Card {
                        fill: color(fill),
                        edge: color(edge),
                        casts: behind == 0,
                    };
                    shape().depth(card, PANEL_RADIUS)
                }
                _ => shape().card(PANEL_RADIUS),
            };
            let shape = surface.when(urgent, |shape| {
                shape.outline(tinted(CRITICAL, URGENT_ALPHA), PANEL_RADIUS)
            });
            let timer = countdown.map(|timer| {
                node::countdown(Countdown {
                    key: format!("{id}-{}", timer.round).into(),
                    rect: [0.0; 4],
                    left: timer.left,
                    running: timer.running.unwrap_or_default(),
                    color: timer.color,
                    opacity: 1.0,
                })
            });
            let content = div()
                .p(RAISED_PAD)
                .col()
                .gap(RAISED_GAP)
                .when_some(min_height, |content, height| {
                    content.min_h(height).justify_between()
                })
                .children(children)
                .when(shown_height.is_some(), |content| {
                    content.absolute().left(0.0).top(0.0).w_full()
                });
            div()
                .size_full()
                .when(shown_height.is_some(), Node::clip)
                .child(shape)
                .child(tint)
                .when(on_click.is_some() && !selected, |node| {
                    node.child(hover_at().hover(PANEL_RADIUS))
                })
                .children(timer)
                .child(content)
        }
    };
    let node = node.named(&id).anchor(frame_anchor(&id)).joins();
    let node = match on_click {
        Some(handler) => node.on_click(handler),
        None => node,
    };
    let node = match on_dismiss {
        Some(handler) => node.on_right(handler),
        None => node,
    };
    let node = node.when_some(on_hover, Node::on_hover);
    match motion {
        card::Motion::Still => node,
        card::Motion::Appear => node.rises(),
        card::Motion::Leave => node.leaves(),
    }
}
