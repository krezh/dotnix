use std::{path::PathBuf, rc::Rc};

use super::{
    build::{Blocks, Opens, Popover},
    sizes::{BADGE_RADIUS, ROW_RADIUS},
    surface::{Look, control},
};
use crate::{
    components::dropdown::Dropdown,
    gpu::{
        node::{Node, Rest, SEMIBOLD, div, glyph, text},
        panel::opener_anchor,
    },
    math::color,
    panel::SharedString,
    theme::{OVERLAY1, SUBTEXT1, TEXT},
    ui::{CONTROL_RADIUS, SMALL_SIZE, STRIP_PAD},
};

const STRIP_CHEVRON: f32 = 14.0;
const BADGE_CHEVRON: f32 = 12.0;
const STRIP_CHEVRON_GAP: f32 = 6.0;
const CHECK: f32 = 14.0;

/// The rows of a list a chip opens, side by side in columns when one would be too tall.
fn in_columns(rows: Vec<Node>) -> Node {
    const TALLEST: usize = 14;
    const MOST: usize = 5;
    let column = || div().col().gap(2.0).glides();
    if rows.len() <= TALLEST {
        return column().p(4.0).children(rows);
    }
    let columns = rows.len().div_ceil(TALLEST).min(MOST);
    let tall = rows.len().div_ceil(columns);
    let mut rows = rows.into_iter();
    div().p(4.0).flex().gap(2.0).children(
        (0..columns).map(|_| column().children(rows.by_ref().take(tall).collect::<Vec<_>>())),
    )
}

/// What shows a chip opens a list: a chevron after its words.
fn chevron(path: Option<PathBuf>, strip: bool) -> Option<Node> {
    let side = if strip { STRIP_CHEVRON } else { BADGE_CHEVRON };
    path.map(|path| glyph(path, side, SUBTEXT1))
}

/// A chip's words and chevron, as they lie on the surface growing from it.
pub fn chip_label(
    words: SharedString,
    strip: bool,
    size: (f32, f32),
    opens: Option<PathBuf>,
) -> Node {
    div()
        .w(size.0)
        .h(size.1)
        .flex()
        .items_center()
        .justify_center()
        .gap(if strip { STRIP_CHEVRON_GAP } else { 4.0 })
        .text_size(if strip { SMALL_SIZE } else { 12.0 })
        .weight(SEMIBOLD)
        .color(SUBTEXT1)
        .child(text(words).nowrap())
        .children(chevron(opens, strip))
}

/// How a chip looks at rest.
pub fn chip_look(strip: bool) -> Look {
    let radius = if strip {
        ROW_RADIUS + STRIP_PAD
    } else {
        BADGE_RADIUS
    };
    (None, radius, None)
}

impl Blocks<'_, '_> {
    /// Side by side, in order; none when there are none.
    pub(super) fn dropdowns(&mut self, dropdowns: Vec<Dropdown>) -> Option<Node> {
        let mut nodes: Vec<Node> = dropdowns
            .into_iter()
            .map(|dropdown| self.dropdown(dropdown))
            .collect();
        match nodes.len() {
            0 => None,
            1 => nodes.pop(),
            _ => Some(div().flex().items_center().gap(8.0).children(nodes)),
        }
    }

    pub(super) fn dropdown(&mut self, dropdown: Dropdown) -> Node {
        const SWATCH: f32 = 9.0;
        let swatch = |tint: u32| div().size(SWATCH).flex_none().bg(color(tint), SWATCH / 2.0);
        let current = dropdown
            .selected
            .and_then(|index| dropdown.choices.get(index));
        let label = current
            .map(|choice| choice.label.clone())
            .unwrap_or_default();
        let current_swatch = current.and_then(|choice| choice.swatch);
        let toggle = dropdown.on_toggle.clone();
        let strip = dropdown.height.is_some();
        let opens = chevron(self.chevron.clone(), strip);
        let chip = match dropdown.height {
            Some(height) => control(Some(Rest::Raised), ROW_RADIUS + STRIP_PAD)
                .flex_none()
                .h(height)
                .px(14.0)
                .gap(STRIP_CHEVRON_GAP)
                .text_size(SMALL_SIZE)
                .weight(SEMIBOLD)
                .color(SUBTEXT1)
                .child(text(label.clone()).nowrap())
                .children(opens),
            None => control(Some(Rest::Raised), BADGE_RADIUS)
                .flex_none()
                .h(24.0)
                .px(8.0)
                .gap(if current_swatch.is_some() { 6.0 } else { 4.0 })
                .text_size(12.0)
                .weight(SEMIBOLD)
                .color(SUBTEXT1)
                .children(current_swatch.map(swatch))
                .child(text(label.clone()).nowrap())
                .children(opens),
        };
        let chip = chip
            .anchor(opener_anchor(&dropdown.id))
            .on_press(toggle.clone());
        {
            let selected = if dropdown.open {
                self.chosen.insert(dropdown.id.clone(), dropdown.selected);
                dropdown.selected
            } else {
                self.chosen
                    .get(&dropdown.id)
                    .copied()
                    .unwrap_or(dropdown.selected)
            };
            let select = dropdown.on_select.clone();
            let check = self.check.clone();
            let rows: Vec<Node> = dropdown
                .choices
                .into_iter()
                .enumerate()
                .map(|(index, choice)| {
                    let current = selected == Some(index);
                    let select = select.clone();
                    let close = toggle.clone();
                    let shown = if current { TEXT } else { SUBTEXT1 };
                    let row = control(None, CONTROL_RADIUS)
                        .h(30.0)
                        .px(8.0)
                        .justify_start()
                        .gap(8.0)
                        .text_size(SMALL_SIZE)
                        .weight(SEMIBOLD)
                        .color(TEXT)
                        .nowrap()
                        .when(current, |row| row.chosen(ROW_RADIUS))
                        .children(choice.glyph.map(|path| glyph(path, 16.0, shown)))
                        .children(choice.swatch.map(swatch))
                        .child(text(choice.label));
                    let end = if current {
                        check.clone().map(|path| glyph(path, CHECK, TEXT))
                    } else {
                        choice
                            .detail
                            .map(|value| div().color(OVERLAY1).child(text(value)))
                    };
                    let row = match end {
                        Some(end) => row.child(div().flex_1().min_w(8.0)).child(end),
                        None => row,
                    };
                    row.on_press(if current {
                        close
                    } else {
                        Rc::new(move |ui| select(index, ui))
                    })
                })
                .collect();
            self.popovers.push(Popover {
                anchor: opener_anchor(&dropdown.id),
                open: dropdown.open,
                opens: Opens::Chip(label, strip),
                list: in_columns(rows),
                on_toggle: toggle,
            });
        }
        chip
    }
}
