use super::{
    sizes::{ICON_GLYPH, ROW_RADIUS, STEPPER_H},
    surface::{control, field, resting},
};
use crate::{
    components::{
        input::{CARET, InputView, PAD_X},
        text::Style as TextStyle,
    },
    gpu::{
        node::{self, Node, div, glyph},
        panel::Easing,
        widget::tinted,
    },
    math::color,
    stage::{CONTENT_IN, CONTENT_OUT},
    theme::{ACCENT, ACCENT_TINT_ALPHA, OVERLAY2, RED, SUBTEXT1, TEXT},
    ui::SMALL_SIZE,
};

/// What a field holds, or its placeholder while it is empty, with the caret while it is typed in.
pub(super) fn typed(held: &str, placeholder: &str, focused: bool) -> Node {
    let empty = held.is_empty();
    let (shown, caret) = match (empty, focused) {
        (true, true) => (format!("{CARET}{placeholder}"), 0..CARET.len()),
        (true, false) => (placeholder.to_owned(), 0..0),
        (false, true) => (
            format!("{held}{CARET}"),
            held.len()..held.len() + CARET.len(),
        ),
        (false, false) => (held.to_owned(), 0..0),
    };
    let accent = TextStyle {
        link: true,
        ..TextStyle::default()
    };
    div()
        .when(empty, |words| words.color(OVERLAY2))
        .child(node::styled(shown, vec![(caret, accent)], Vec::new(), None))
}

pub(super) const LINE: f32 = 18.0;
pub(super) const LEAD_GLYPH: f32 = 16.0;
/// Between what is in a field.
pub(super) const GAP: f32 = 8.0;
const PAD_Y: f32 = 9.0;
const CLEAR_SIDE: f32 = 24.0;

/// The buttons at a field's end.
pub(super) struct Ends {
    pub clear: Option<Node>,
    pub send: Option<Node>,
}

pub(super) fn ends(view: InputView) -> Ends {
    const STOP_SIDE: f32 = 11.0;
    let empty = view.text.is_empty();
    let ready = view.on_send.is_some();
    let stopping = view.busy && view.on_stop.is_some();
    let lit = f32::from(u8::from(stopping));
    let layer = || {
        div()
            .absolute()
            .inset(0.0)
            .flex()
            .items_center()
            .justify_center()
    };
    let send = view.send_glyph.map(|path| {
        let tint = if ready { ACCENT } else { SUBTEXT1 };
        let arrow = layer().child(glyph(path, ICON_GLYPH, tint)).eases(
            Easing::Strength,
            1.0 - lit,
            CONTENT_IN,
        );
        let stop = layer()
            .bg(tinted(RED, ACCENT_TINT_ALPHA), ROW_RADIUS)
            .child(div().size(STOP_SIDE).bg(color(RED), 2.5))
            .eases(Easing::Strength, lit, CONTENT_IN);
        let send = control(Some(resting(ready)), ROW_RADIUS)
            .size(STEPPER_H)
            .flex_none()
            .child(stop)
            .child(arrow);
        match (stopping, view.on_stop, view.on_send) {
            (true, Some(handler), _) | (false, _, Some(handler)) => send.on_click(handler),
            _ => send,
        }
    });
    let clear = view.clear.map(|(path, handler)| {
        control(None, ROW_RADIUS)
            .flex_none()
            .size(CLEAR_SIDE)
            .color(OVERLAY2)
            .lit(TEXT)
            .child(glyph(path, LEAD_GLYPH, OVERLAY2))
            .on_click(handler)
            .eases(
                Easing::Strength,
                f32::from(u8::from(!empty)),
                if empty { CONTENT_OUT } else { CONTENT_IN },
            )
            .when(empty, Node::inert)
    });
    Ends { clear, send }
}

pub(in crate::gpu) fn input(mut view: InputView) -> Node {
    let words = typed(&view.text, &view.placeholder, view.focused);
    let inset = (LINE + 2.0 * PAD_Y - STEPPER_H) / 2.0;
    let led = view.glyph.take().map(|path| {
        div()
            .flex_none()
            .h(LINE + 2.0 * PAD_Y)
            .pl(PAD_X)
            .flex()
            .items_center()
            .child(glyph(path, LEAD_GLYPH, OVERLAY2))
    });
    let start = if led.is_some() { 0.0 } else { PAD_X };
    let max_lines = view.max_lines;
    let node = field(view.focused, view.wrong)
        .named(&format!("input-{}", view.placeholder))
        .yields()
        .eases(
            Easing::Strength,
            f32::from(u8::from(!view.away)),
            if view.away { CONTENT_OUT } else { CONTENT_IN },
        )
        .when(view.away, Node::inert)
        .when_some(view.on_focus.take(), Node::on_click)
        .beams(view.busy);
    let Ends { clear, send } = ends(view);
    node.child(
        div()
            .flex()
            .items_end()
            .gap(GAP)
            .pr(inset)
            .children(led)
            .child(
                div()
                    .flex_1()
                    .min_w(0.0)
                    .pl(start)
                    .pr(PAD_X)
                    .py(PAD_Y)
                    .child(
                        div()
                            .max_h(LINE * max_lines.max(1) as f32)
                            .clip()
                            .col()
                            .justify_end()
                            .text_size(SMALL_SIZE)
                            .line(LINE)
                            .child(words),
                    ),
            )
            .children(clear.map(|clear| clear.mb((LINE + 2.0 * PAD_Y - CLEAR_SIDE) / 2.0)))
            .children(send.map(|send| div().flex_none().pb(inset).child(send))),
    )
}
