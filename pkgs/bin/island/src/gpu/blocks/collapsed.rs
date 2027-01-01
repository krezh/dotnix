//! A field folded to its glyph where there is little room. With room beside it, it opens in place;
//! without, it pops out of its glyph as a dropdown's list does, over what is beside it.

use std::rc::Rc;

use super::{
    build::{Blocks, Opens, Popover},
    input::{Ends, GAP, LEAD_GLYPH, LINE, ends, typed},
    sizes::{ICON_GLYPH, STEPPER_H},
    surface::{control, field, field_edges, sunk},
};
use crate::{
    components::{
        input::{Collapsed, InputView, PAD_X},
        tabs::PILL_SPRING,
    },
    gpu::{
        node::{Node, div, glyph},
        panel::{Easing, opener_anchor},
        widget::tinted,
    },
    stage::{CONTENT_IN, CONTENT_OUT},
    theme::{ACCENT, ACCENT_TINT_ALPHA, OVERLAY2, TEXT},
    ui::{CONTROL_RADIUS, SMALL_SIZE, STRIP_PAD},
};

/// What the field holds and the buttons at its end, `width` by `height`, after its glyph when it
/// is `led` by one.
fn held(view: InputView, (width, height): (f32, f32), led: bool) -> Node {
    let start = if led { PAD_X + LEAD_GLYPH + GAP } else { PAD_X };
    let words = typed(&view.text, &view.placeholder, view.focused);
    let Ends { clear, send } = ends(view);
    div()
        .w(width)
        .h(height)
        .flex()
        .items_center()
        .pr((height - STEPPER_H) / 2.0)
        .child(
            div().flex_1().min_w(0.0).pl(start).pr(PAD_X).child(
                div()
                    .max_h(LINE)
                    .clip()
                    .col()
                    .justify_end()
                    .text_size(SMALL_SIZE)
                    .line(LINE)
                    .color(TEXT)
                    .child(words),
            ),
        )
        .children(clear)
        .children(send)
}

impl Blocks<'_, '_> {
    /// `view` as a square `height` tall, opening as `how` says.
    pub(super) fn collapsed(&mut self, view: InputView, how: Collapsed, height: f32) -> Node {
        let Collapsed {
            id,
            width: full,
            on_leave,
        } = how;
        // Popping out is right anywhere, so it does until its place has been laid out once.
        let cramped = self.cramped.get(&id).copied().unwrap_or(true);
        self.collapsing.push((id.clone(), full));
        let (focused, wrong, away) = (view.focused, view.wrong, view.away);
        let holds = !view.text.is_empty();
        let open = !cramped && (focused || holds);
        let lit = cramped && holds;
        let sends = view.send_glyph.is_some();
        let (path, side) = match &view.send_glyph {
            Some(path) => (Some(path.clone()), ICON_GLYPH),
            None => (view.glyph.clone(), LEAD_GLYPH),
        };
        let on_focus = view.on_focus.clone();
        let strength = |shown: bool| f32::from(u8::from(shown));

        let width = if open { full } else { height };
        let stretched = |node: Node| {
            node.absolute()
                .top(0.0)
                .right(0.0)
                .w(width)
                .h(height)
                .eases(Easing::Edge { right: false }, -width, PILL_SPRING)
        };
        let fill = sunk(if open {
            div().types(CONTROL_RADIUS)
        } else {
            control(None, CONTROL_RADIUS).tip_name(view.placeholder.clone())
        });
        let home = (height - side) / 2.0;
        let mark_at = if open && !sends {
            height - full + PAD_X
        } else {
            home
        };
        let mark = |tint: u32, shown: bool| {
            path.clone().map(|path| {
                glyph(path, side, tint)
                    .absolute()
                    .top(home)
                    .left(mark_at)
                    .eases(Easing::Shift { x: 1.0, y: 0.0 }, mark_at, PILL_SPRING)
                    .eases(Easing::Strength, strength(shown), CONTENT_IN)
            })
        };
        let chip = div()
            .flex_none()
            .size(height)
            .anchor(opener_anchor(&id))
            .eases(
                Easing::Strength,
                strength(!away),
                if away { CONTENT_OUT } else { CONTENT_IN },
            )
            .when(away, Node::inert)
            .child(stretched(fill).when_some(on_focus.clone(), Node::on_click))
            .child(
                div()
                    .absolute()
                    .inset(0.0)
                    .inert()
                    .bg(tinted(ACCENT, ACCENT_TINT_ALPHA), CONTROL_RADIUS)
                    .eases(Easing::Strength, strength(lit), CONTENT_IN),
            )
            .children(field_edges(focused && !cramped, wrong).map(stretched))
            .children(mark(OVERLAY2, !lit && !(open && sends)))
            .children(mark(ACCENT, lit));
        if !cramped {
            return chip.child(
                held(view, (full, height), !sends)
                    .absolute()
                    .top(0.0)
                    .right(0.0)
                    .when(!open, Node::inert)
                    .eases(Easing::Strength, strength(open), PILL_SPRING),
            );
        }
        let stay = on_focus.unwrap_or_else(|| Rc::new(|_| {}));
        let list = div()
            .p(STRIP_PAD)
            .named(&id)
            .blocks()
            .on_click(Rc::new(|_| {}))
            .child(
                field(true, wrong)
                    .w(full)
                    .h(height)
                    .on_click(stay)
                    .child(held(view, (full, height), !sends)),
            );
        self.popovers.push(Popover {
            anchor: opener_anchor(&id),
            open: focused,
            opens: Opens::Field {
                glyph: path.map(|path| (path, side)),
                sends,
                lit,
                wrong,
            },
            list,
            on_toggle: on_leave,
        });
        chip
    }
}
