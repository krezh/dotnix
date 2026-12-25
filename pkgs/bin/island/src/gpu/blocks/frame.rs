use super::sizes::{ROW_RADIUS, WASH_ALPHA};
use crate::{
    components::card::{
        FrameView, Layer, Look, RAISED_GAP, RAISED_PAD, {self},
    },
    gpu::{
        depth::Depth,
        node::{self, Node, div},
        panel::{Countdown, Easing, frame_anchor},
        widget::tinted,
    },
    math::color,
    stage::CONTENT_IN,
    theme::{
        CARD_ALPHA, CARD_GLOW, CRITICAL, SELECTED_ALPHA, SURFACE1, TINT, URGENT_GLOW, layer_card,
    },
    ui::{CONTROL_RADIUS, PANEL_RADIUS, STRIP_PAD},
};

const URGENT_ALPHA: u8 = 0xb3;
/// How strong an urgent card's edge is on glass of its own.
const ON_GLASS_ALPHA: u8 = 0xbf;
/// A card holding a group of controls or rows.
pub(in crate::gpu) const GROUP_RADIUS: f32 = ROW_RADIUS + STRIP_PAD;

fn layer_depth(layer: Layer) -> Depth {
    let card = layer_card(layer.behind, layer.urgent);
    let forward = (1.0 - layer.behind).clamp(0.0, 1.0);
    let strength = if layer.urgent { URGENT_GLOW } else { CARD_GLOW } * forward;
    let glow = layer.glow.map(|glow| {
        (
            color(glow.color).map(|channel| channel * strength),
            (glow.x - layer.drawn_in, glow.y),
        )
    });
    if layer.on_glass {
        return Depth::Lit {
            edge: layer.urgent.then(|| tinted(CRITICAL, ON_GLASS_ALPHA)),
            glow,
        };
    }
    Depth::Card {
        glass: card.glass,
        edge: (color(card.edge.0), color(card.edge.1)),
        casts: forward,
        glow,
    }
}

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
        Look::Raised { .. } | Look::Layered(_) => {
            let (drawn_in, faded) = match look {
                Look::Layered(layer) => (layer.drawn_in, layer.faded),
                _ => (0.0, 0.0),
            };
            let shape = || {
                div()
                    .absolute()
                    .left(drawn_in)
                    .right(drawn_in)
                    .top(0.0)
                    .when_some(shown_height, Node::h)
                    .when(shown_height.is_none(), Node::h_full)
            };
            let hover_at = shape;
            let tint = shape()
                .bg(chosen, PANEL_RADIUS)
                .eases(Easing::Strength, lit, CONTENT_IN);
            let shape = match look {
                Look::Layered(layer) => shape().depth(layer_depth(layer), PANEL_RADIUS),
                _ => shape()
                    .card(PANEL_RADIUS)
                    .when(matches!(look, Look::Raised { urgent: true }), |shape| {
                        shape.outline(tinted(CRITICAL, URGENT_ALPHA), PANEL_RADIUS)
                    }),
            };
            let timer = countdown.map(|timer| {
                node::countdown(Countdown {
                    key: format!("{id}-{}", timer.round).into(),
                    rect: [0.0; 4],
                    left: timer.left,
                    running: timer.running.unwrap_or_default(),
                    color: timer.color,
                    opacity: 1.0,
                    clip: None,
                })
            });
            let content = div()
                .p(RAISED_PAD)
                .opacity(1.0 - faded.clamp(0.0, 1.0))
                .col()
                .gap(RAISED_GAP)
                .when_some(min_height, |content, height| {
                    content.min_h(height).justify_between()
                })
                .children(children);
            let content = match shown_height {
                Some(height) => div()
                    .absolute()
                    .left(0.0)
                    .top(0.0)
                    .w_full()
                    .h(height)
                    .clip()
                    .child(content.absolute().left(0.0).top(0.0).w_full()),
                None => content,
            };
            div()
                .size_full()
                .when_some(shown_height, Node::h)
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
    }
}
