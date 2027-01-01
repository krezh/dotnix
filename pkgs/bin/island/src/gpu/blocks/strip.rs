use std::rc::Rc;

use super::{
    build::Blocks,
    sizes::{PILL, ROW_RADIUS},
    surface::{control, raised_pill, strip_surface},
};
use crate::{
    components::{
        button::STRIP_GLYPH,
        tabs::{PILL_SPRING, TabLabel},
    },
    gpu::{
        node::{Node, SEMIBOLD, div, glyph, moving, text},
        panel::Easing,
    },
    math::color,
    theme::{ACCENT, OVERLAY1, SUBTEXT1, TEAL, TEXT},
    ui::{SMALL_SIZE, STRIP_PAD},
};

const STRIP_TAB_H: f32 = 28.0;
const STRIP_TAB_GAP: f32 = 2.0;
const STRIP_TAB_PAD: f32 = 14.0;
const COUNT_GAP: f32 = 7.0;
const COUNT_SIZE: f32 = 12.0;
/// Before a strip tab's label, such as whether a player plays.
const STRIP_DOT: f32 = 6.0;
const STRIP_DOT_GAP: f32 = 6.0;
/// After a strip tab's label, once what it holds is done.
const DONE: f32 = 12.0;

impl Blocks<'_, '_> {
    pub(super) fn strip(
        &mut self,
        labels: Vec<TabLabel>,
        selected: usize,
        on_select: crate::components::tabs::Select,
        wide: bool,
    ) -> Node {
        let mut pill_at = 0.0;
        let mut tabs = Vec::new();
        let mut pill_w = 0.0;
        let mut x = 0.0;
        for (index, tab) in labels.into_iter().enumerate() {
            let label = if tab.glyph.is_some() {
                STRIP_GLYPH
            } else {
                self.painting
                    .painter
                    .line(&tab.label, SMALL_SIZE, SEMIBOLD, self.painting.scale)
                    .width
                    .ceil()
            };
            let count = tab.count.as_ref().map(|count| {
                self.painting
                    .painter
                    .line(count, COUNT_SIZE, SEMIBOLD, self.painting.scale)
                    .width
                    .ceil()
            });
            let dot = tab.dot.map_or(0.0, |_| STRIP_DOT + STRIP_DOT_GAP);
            let done = self.check.clone().filter(|_| tab.done);
            let width = dot
                + label
                + count.map_or(0.0, |count| COUNT_GAP + count)
                + done.as_ref().map_or(0.0, |_| COUNT_GAP + DONE)
                + 2.0 * STRIP_TAB_PAD;
            let picked = index == selected;
            if picked {
                pill_at = x;
                pill_w = width;
            }
            x += width + STRIP_TAB_GAP;
            let select = on_select.clone();
            let tint = if picked { TEXT } else { SUBTEXT1 };
            let mut node = control(None, ROW_RADIUS)
                .flex_none()
                .w(width)
                .h(STRIP_TAB_H)
                .gap(COUNT_GAP)
                .text_size(SMALL_SIZE)
                .weight(SEMIBOLD)
                .color(tint)
                .when(picked, Node::unlit)
                .children(tab.dot.map(|tint| {
                    div()
                        .size(STRIP_DOT)
                        .flex_none()
                        .mr(STRIP_DOT_GAP - COUNT_GAP)
                        .bg(color(tint), PILL)
                }));
            node = match tab.glyph {
                Some(path) => node
                    .child(glyph(path, STRIP_GLYPH, tint))
                    .tip_name(tab.label),
                None => node.child(text(tab.label).nowrap()),
            };
            if let Some(count) = tab.count {
                node = node.child(
                    div()
                        .text_size(COUNT_SIZE)
                        .color(if picked { ACCENT } else { OVERLAY1 })
                        .child(moving(count).nowrap()),
                );
            }
            node = node.children(done.map(|path| glyph(path, DONE, TEAL)));
            tabs.push(node.on_click(Rc::new(move |ui| select(index, ui))));
        }
        let pill = div()
            .absolute()
            .top(0.0)
            .left(pill_at)
            .w(pill_w)
            .h(STRIP_TAB_H)
            .depth(raised_pill(), ROW_RADIUS)
            .chosen_glass(ROW_RADIUS)
            .eases(Easing::Edge { right: false }, pill_at, PILL_SPRING)
            .eases(Easing::Edge { right: true }, pill_at + pill_w, PILL_SPRING);
        strip_surface(div().flex_none().when(wide, Node::w_full).p(STRIP_PAD)).child(
            div()
                .w((x - STRIP_TAB_GAP).max(0.0))
                .h(STRIP_TAB_H)
                .flex()
                .gap(STRIP_TAB_GAP)
                .glides()
                .child(pill)
                .children(tabs),
        )
    }
}
