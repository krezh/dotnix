use std::rc::Rc;

use super::{
    build::Blocks,
    buttons::{button_node, icon_strip},
    header::{header_row_with, led},
    input::input,
    sizes::{ROW_RADIUS, STATUS_DOT},
    surface::control,
};
use crate::{
    components::tabs::{PILL_SPRING, TabLabel},
    gpu::{
        depth::Depth,
        node::{self, Node, SEMIBOLD, div, glyph, moving, text},
        panel::{Easing, PulseKind, beside_anchor},
        renderer::Covers,
        widget::tinted,
    },
    math::color,
    panel::{InputView, Listed, PLACED_MARGIN, Pages, Placed, Views},
    theme::{SUBTEXT1, TEXT, TINT},
    ui::{BLOCK_GAP, CONTROL_RADIUS, HEADER_H, SMALL_SIZE, TEXT_SIZE},
};

/// Under a pill's glass where no track lies beneath it.
const TABS_BASE_ALPHA: u8 = 0x0d;
const TAB_W: f32 = 96.0;
const GLYPH_TAB_W: f32 = 48.0;
const TAB_GAP: f32 = 4.0;
/// Between two of [`Block::Pages`] as they slide.
const PAGE_GAP: f32 = 24.0;
/// A field in a header, such as what to add to its list.
const HEADER_FIELD_W: f32 = 280.0;
const ROW_FIELD_W: f32 = 240.0;
/// A collapsed field in either.
const FIELD_H: f32 = 36.0;
/// Past the gap between a row's buttons.
const ROW_FIELD_GAP: f32 = 3.0;

impl Blocks<'_, '_> {
    pub(super) fn pages(&mut self, pages: Pages, at: &str) -> Node {
        let Pages {
            width,
            shown,
            at: along,
            pages,
        } = pages;
        let held: Vec<Node> = pages
            .into_iter()
            .enumerate()
            .map(|(index, blocks)| {
                let aside = (index as f32 - along) * (width + PAGE_GAP);
                let page = div()
                    .w(width)
                    .left(aside)
                    .col()
                    .gap(BLOCK_GAP)
                    .children(self.all(blocks, &format!("{at}-{index}")));
                if index == shown {
                    page
                } else {
                    page.absolute().top(0.0).inert()
                }
            })
            .collect();
        div().w(width).flex_none().children(held)
    }

    pub(super) fn placed(&mut self, placed: Placed, at: &str) -> Node {
        let scroll = match &placed.list {
            Some(list) => list.scroll.clone(),
            None => format!("{at}-scroll").into(),
        };
        let listed = placed.list.is_some();
        let Listed { glass, seek, .. } = placed.list.unwrap_or_default();
        let reach = (placed.height - placed.visible.unwrap_or(placed.height)).max(0.0);
        let offset = self.painting.offsets.get(&scroll).copied().unwrap_or(0.0);
        let sought = seek
            .map(|seek| offset + (seek.to.clamp(0.0, reach) - offset) * seek.share.clamp(0.0, 1.0));
        let shown = placed.visible.map(|visible| {
            let from = sought.unwrap_or(offset).min(reach) - PLACED_MARGIN;
            (from, from + visible + 2.0 * PLACED_MARGIN)
        });
        let mut left_out = false;
        let blocks: Vec<Node> = placed
            .blocks
            .into_iter()
            .enumerate()
            .filter_map(|(index, (place, block))| {
                let top = place.y;
                if let Some((from, to)) = shown
                    && (top + place.height < from || top > to)
                {
                    left_out = true;
                    return None;
                }
                let inner = self.block(block, &format!("{at}-{index}"));
                let covers = Covers {
                    rects: place.covers.map(|cover| cover.rect),
                    by: [place.covers[0].by, place.covers[1].by, 0.0, 0.0],
                };
                let content = match place.drawn {
                    Some(drawn) => div()
                        .absolute()
                        .left(0.0)
                        .right(0.0)
                        .bottom(0.0)
                        .h(drawn)
                        .flex()
                        .child(inner.flex_1().min_w(0.0)),
                    None => div().w_full().when(listed, Node::joins).child(inner),
                };
                Some(
                    div()
                        .absolute()
                        .left(place.inset + place.offset)
                        .right(place.inset - place.offset)
                        .top(top)
                        .h(place.height)
                        .opacity(place.opacity.clamp(0.0, 1.0))
                        .when(place.drawn.is_some(), Node::clip)
                        .under(covers)
                        .when(place.leaving, Node::inert)
                        .when(listed, Node::joins)
                        .flex()
                        .items_center()
                        .child(content),
                )
            })
            .collect();
        let content = div()
            .flex_none()
            .min_w(placed.width)
            .h(placed.height)
            .when(listed, |content| {
                content.glides().child(match glass {
                    Some(glass) => div()
                        .absolute()
                        .left(0.0)
                        .right(0.0)
                        .top(glass.y)
                        .h(glass.height)
                        .opacity(glass.opacity.clamp(0.0, 1.0))
                        .glass(CONTROL_RADIUS),
                    None => div(),
                })
            })
            .children(blocks);
        match placed.visible {
            Some(visible) => div()
                .h(visible)
                .min_w(placed.width)
                .when(true, |list| match sought {
                    Some(offset) => list.scrolled_to(scroll, offset),
                    None => list.scrolls(scroll),
                })
                .shows_aside(placed.aside)
                .spills(placed.spill)
                .when(left_out, |list| list.redraws_after(PLACED_MARGIN / 2.0))
                .soft_edges()
                .soft_within(placed.still - visible)
                .scrolls_within(placed.rewind.unwrap_or(f32::INFINITY))
                .child(content),
            None => content,
        }
    }

    pub(super) fn views_header(&mut self, views: Views) -> Node {
        // With nothing between its ends, what it is about takes all the room the buttons leave.
        let ends = views.tabs.is_empty() && views.status.is_none();
        let tabs = if views.tabs.is_empty() {
            div()
        } else {
            self.strip(views.tabs, views.selected, views.on_select, false)
        };
        let lead = led(views.back, views.lead);
        let pick = self.dropdowns(views.picks).or_else(|| {
            views
                .segments
                .map(|segments| self::tabs(segments.labels, segments.selected, segments.on_select))
        });
        let pick = match views.field {
            Some(field) => Some(
                div()
                    .flex()
                    .items_center()
                    .gap(8.0)
                    .child(self.header_field(field, HEADER_FIELD_W))
                    .children(pick),
            ),
            None => pick,
        };
        let status = views.status.map(|status| {
            div()
                .flex()
                .items_center()
                .gap(8.0)
                .min_w(0.0)
                .text_size(SMALL_SIZE)
                .color(status.color)
                .when(status.busy, |row| {
                    row.child(
                        node::pulse(PulseKind::Dot(0), color(status.color), STATUS_DOT / 2.0)
                            .size(STATUS_DOT)
                            .flex_none(),
                    )
                })
                .when(!status.text.is_empty(), |row| {
                    row.child(div().min_w(0.0).truncate().child(moving(status.text)))
                })
                .when_some(status.figure, |row, figure| {
                    row.child(
                        div()
                            .flex_none()
                            .weight(SEMIBOLD)
                            .color(TEXT)
                            .child(moving(figure)),
                    )
                })
        });
        let pick = match (status, pick) {
            (Some(status), Some(pick)) => Some(
                div()
                    .flex()
                    .items_center()
                    .gap(12.0)
                    .child(status)
                    .child(pick),
            ),
            (status, pick) => status.or(pick),
        };
        let icons = icon_strip(views.icons);
        if ends {
            header_row_with(
                lead.unwrap_or_else(div),
                false,
                None,
                pick,
                views.buttons,
                icons,
            )
        } else {
            header_row_with(tabs, true, lead, pick, views.buttons, icons)
        }
    }

    /// A field as wide as this, unless it collapses.
    fn header_field(&mut self, mut field: InputView, width: f32) -> Node {
        match field.collapsed.take() {
            Some(how) => self.collapsed(field, how, FIELD_H),
            None => div().w(width).child(input(field)),
        }
    }

    pub(super) fn views_row(&mut self, views: Views) -> Node {
        let lead = led(views.back, views.lead);
        let tabs = (!views.tabs.is_empty())
            .then(|| self.strip(views.tabs, views.selected, views.on_select, false));
        let pick = self.dropdowns(views.picks);
        let icons = icon_strip(views.icons);
        let beside = views
            .field
            .as_ref()
            .and_then(|field| field.collapsed.as_ref())
            .map(|how| beside_anchor(&how.id));
        let field = views
            .field
            .map(|field| self.header_field(field, ROW_FIELD_W));
        div()
            .min_h(HEADER_H)
            .flex()
            .items_center()
            .when(!views.centered, |row| row.justify_between().gap(16.0))
            .when(views.centered, Node::justify_center)
            .child(
                div()
                    .min_w(0.0)
                    .flex()
                    .items_center()
                    .gap(12.0)
                    .when_some(beside, Node::anchor)
                    .children(lead)
                    .children(tabs)
                    .children(pick),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(6.0)
                    .children(field.map(|field| field.mr(ROW_FIELD_GAP)))
                    .children(views.buttons.into_iter().map(button_node))
                    .children(icons),
            )
    }
}

pub(super) fn tabs(
    labels: Vec<TabLabel>,
    selected: usize,
    on_select: crate::components::tabs::Select,
) -> Node {
    let glyphs = !labels.is_empty() && labels.iter().all(|tab| tab.glyph.is_some());
    let tab_w = if glyphs { GLYPH_TAB_W } else { TAB_W };
    let width = labels.len() as f32 * (tab_w + TAB_GAP) - TAB_GAP;
    let pill_at = selected as f32 * (tab_w + TAB_GAP);
    let pill = div()
        .absolute()
        .top(0.0)
        .left(pill_at)
        .w(tab_w)
        .h(HEADER_H)
        .depth(Depth::Raised(tinted(TINT, TABS_BASE_ALPHA)), ROW_RADIUS)
        .chosen_glass(ROW_RADIUS)
        .eases(Easing::Edge { right: false }, pill_at, PILL_SPRING)
        .eases(Easing::Edge { right: true }, pill_at + tab_w, PILL_SPRING);
    div()
        .flex_none()
        .w(width)
        .h(HEADER_H)
        .flex()
        .gap(TAB_GAP)
        .glides()
        .child(pill)
        .children(labels.into_iter().enumerate().map(|(index, tab)| {
            let picked = index == selected;
            let select = on_select.clone();
            let tint = if picked { TEXT } else { SUBTEXT1 };
            let node = control(None, ROW_RADIUS)
                .w(tab_w)
                .h(HEADER_H)
                .text_size(TEXT_SIZE)
                .weight(SEMIBOLD)
                .color(tint)
                .when(picked, Node::unlit);
            match tab.glyph {
                Some(path) => node.child(glyph(path, 18.0, tint)).tip_name(tab.label),
                None => node.child(text(tab.label).nowrap()),
            }
            .on_click(Rc::new(move |ui| select(index, ui)))
        }))
}
