use std::path::PathBuf;

use super::{
    build::Blocks,
    buttons::buttons_shown,
    input::typed,
    item::trail_node,
    marks::{chip, flags, keycaps},
    sheet::sheet_node,
    sizes::{BADGE_RADIUS, BUTTON_GAP, CAPTION, FLAG, FLAG_GAP, ROW_RADIUS, SEARCH_ICON},
    surface::{card_surface, field, washed},
    text::empty,
};
use crate::{
    components::{
        card::{self},
        empty::EmptyView,
        list::ROWS,
        search::{
            POINTED_SPRING, Preview, ROW_STRIDE, RowIcon, RowScroll, SECTION_SHARE,
            SELECTION_SPRING, SearchPreview, SearchRow, SearchView,
        },
    },
    gpu::{
        depth::Depth,
        node::{self, Node, SEMIBOLD, div, glyph, moving, text},
        panel::Easing,
        records,
        widget::tinted,
    },
    math::color,
    panel::{ButtonRow, IconButton, SharedString},
    theme::{CARD_BORDER_ALPHA, CRUST, HOVER_ALPHA, OVERLAY1, OVERLAY2, SUBTEXT1, SURFACE1, TINT},
    ui::{CARD_PAD, CONTROL_RADIUS, HEADING_SIZE, SMALL_SIZE, TEXT_SIZE, TITLE_SIZE},
};

const SEARCH_PICTURE_W: f32 = 56.0;
const SEARCH_SLOT_H: f32 = 40.0;
const ROW_MARK: f32 = 14.0;
const HEADING_MARK: f32 = 16.0;
const VALUE_LABEL_W: f32 = 60.0;
const KEYS_LABEL_W: f32 = 92.0;
const KEYS_STAGE_GAP: f32 = 14.0;
const KEYS_STAGE_PAD: f32 = 22.0;
const KEYS_NAME_W: f32 = 400.0;
/// A sheet of results, every group shown at once.
const SHEET_W: f32 = 1072.0;
/// Between a search note's glyph and its words.
const NOTE_GAP: f32 = 6.0;

impl Blocks<'_, '_> {
    pub(super) fn search(&mut self, mut view: SearchView) -> Node {
        const WIDTH: f32 = 560.0;
        const LIST_W: f32 = 400.0;
        const PANE_W: f32 = 460.0;
        const PANE_GAP: f32 = 10.0;
        const ROW_GAP: f32 = 2.0;
        let compact = view.compact;
        let (field_h, pad, field_glyph, size, row_h) = if compact {
            (36.0, 12.0, 16.0, SMALL_SIZE, 46.0)
        } else {
            (48.0, 16.0, 18.0, HEADING_SIZE, ROW_STRIDE - ROW_GAP)
        };
        let section_h = (row_h + ROW_GAP) * SECTION_SHARE - ROW_GAP;
        let field = field(view.focused, false)
            .flex_none()
            .h(field_h)
            .px(pad)
            .flex()
            .items_center()
            .text_size(size)
            .when_some(view.glyph.clone(), |field, path| {
                field.child(
                    div()
                        .flex_none()
                        .pr(8.0)
                        .child(glyph(path, field_glyph, OVERLAY2)),
                )
            });
        let field = if view.focused || view.query.is_empty() {
            field.child(
                div().min_w(0.0).flex().justify_end().clip().child(
                    typed(&view.query, &view.placeholder, view.focused)
                        .nowrap()
                        .flex_none(),
                ),
            )
        } else {
            field.child(div().min_w(0.0).truncate().child(text(view.query.clone())))
        };
        let field = field.when_some(view.on_focus.clone(), Node::on_click);
        let note = view.note.take();
        let field = field.when(note.is_some() || view.segments.is_some(), |field| {
            field.child(div().flex_1().min_w(8.0))
        });
        let field = field.when_some(note, |field, (glyph, words)| {
            field.child(
                div()
                    .flex()
                    .items_center()
                    .gap(NOTE_GAP)
                    .mr(NOTE_GAP * 2.0)
                    .text_size(CAPTION)
                    .color(OVERLAY1)
                    .when_some(glyph, |note, glyph| {
                        note.child(self::glyph(glyph, FLAG, OVERLAY1))
                    })
                    .child(text(words).nowrap()),
            )
        });
        let field = match view.segments.take() {
            Some(segments) => field.child(self.strip(
                segments.labels,
                segments.selected,
                segments.on_select,
                false,
            )),
            None => field,
        };
        let filters = view.filters.map(|filters| {
            let strip = self.strip(
                filters.tabs,
                filters.selected,
                filters.on_select,
                view.status.is_none(),
            );
            match view.status.clone() {
                Some(status) => div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(12.0)
                    .child(strip)
                    .child(
                        div()
                            .min_w(0.0)
                            .truncate()
                            .text_size(SMALL_SIZE)
                            .color(OVERLAY2)
                            .child(text(status)),
                    ),
                None => strip,
            }
        });
        let beside = std::mem::take(&mut view.beside);
        let beside = (!beside.is_empty()).then(|| self.all(beside, "search-beside"));
        let table = view.table.take();
        if let Some(sheet) = view.sheet.take() {
            let height = view
                .list_height
                .unwrap_or(ROWS as f32 * row_h + (ROWS - 1) as f32 * ROW_GAP);
            let width = view.list_width.unwrap_or(SHEET_W);
            let nothing = sheet
                .cards
                .is_empty()
                .then(|| nothing(view.empty, &view.query, view.glyph, view.unmatched));
            let body = div()
                .flex_none()
                .w(width)
                .h(height)
                .child(sheet_node(sheet, width, height))
                .children(nothing);
            return div()
                .col()
                .gap(10.0)
                .child(field)
                .children(filters)
                .child(body);
        }
        let bare = match &table {
            Some(table) => table.rows.is_empty(),
            None => view.rows.is_empty(),
        };
        let slot_w = if view.pictures {
            SEARCH_PICTURE_W
        } else {
            SEARCH_ICON
        };
        let mut y = 0.0;
        let mut pill_y = None;
        let mut items = Vec::new();
        for row in view.rows {
            if let Some(section) = row.section.clone() {
                items.push(
                    div()
                        .flex_none()
                        .h(section_h)
                        .px(10.0)
                        .flex()
                        .items_end()
                        .text_size(CAPTION)
                        .weight(SEMIBOLD)
                        .color(OVERLAY2)
                        .child(text(section).nowrap()),
                );
                y += section_h + ROW_GAP;
            }
            if row.selected {
                pill_y = Some(y);
            }
            y += row_h + ROW_GAP;
            items.push(search_row(row, slot_w, row_h, compact));
        }
        let fill = view.fill;
        let width = view.list_width.unwrap_or(if view.preview.is_some() {
            LIST_W
        } else {
            WIDTH
        });
        let list_h = view
            .list_height
            .unwrap_or(ROWS as f32 * row_h + (ROWS - 1) as f32 * ROW_GAP);
        let spring = if view.pointed {
            POINTED_SPRING
        } else {
            SELECTION_SPRING
        };
        let pill = pill_y.map(|at| {
            div()
                .absolute()
                .left(0.0)
                .right(0.0)
                .top(at)
                .h(row_h)
                .glass(ROW_RADIUS)
                .eases(Easing::Shift { x: 0.0, y: 1.0 }, at, spring)
        });
        let nothing = bare.then(|| nothing(view.empty, &view.query, view.glyph, view.unmatched));
        if bare && view.preview.is_some() && beside.is_none() {
            let body = div()
                .flex_none()
                .w(width + PANE_GAP + PANE_W)
                .h(list_h)
                .children(nothing);
            return div()
                .col()
                .gap(10.0)
                .child(field)
                .children(filters)
                .child(body);
        }
        let held = match table {
            Some(table) => records::table(table),
            None => div()
                .col()
                .flex_none()
                .gap(ROW_GAP)
                .glides()
                .children(items),
        };
        let list = div()
            .flex_none()
            .when(fill, Node::w_full)
            .when(!fill, |list| list.w(width))
            .h(list_h);
        let list = if view.list_height.is_some() {
            list.scrolls("search-rows")
        } else {
            let offset = match &view.on_scroll {
                RowScroll::Steps(_) => 0.0,
                RowScroll::Smooth { offset, .. } => *offset,
            };
            list.scrolled_to("search-rows", offset)
                .on_rows(view.on_scroll)
        };
        let list = list
            .soft_edges()
            .children(pill)
            .child(held)
            .children(nothing);
        let body = match (view.preview, beside) {
            (_, Some(beside)) => div()
                .flex()
                .gap(card::GAP)
                .child(
                    div()
                        .flex_none()
                        .when_some(view.list_width, |column, width| column.w(width))
                        .child(list),
                )
                .child(div().flex_1().min_w(0.0).h(list_h).col().children(beside)),
            (Some(preview), None) => div()
                .flex()
                .gap(PANE_GAP)
                .child(list)
                .child(search_preview(preview, PANE_W, list_h)),
            (None, None) => list,
        };
        div()
            .col()
            .gap(10.0)
            .child(field)
            .children(filters)
            .child(body)
    }
}

fn search_row(row: SearchRow, slot_w: f32, height: f32, compact: bool) -> Node {
    let name = div().truncate().child(text(row.name));
    let name = if row.mono {
        name.mono().text_size(TEXT_SIZE).weight(SEMIBOLD)
    } else {
        name.text_size(if compact { TEXT_SIZE } else { TITLE_SIZE })
            .weight(SEMIBOLD)
    };
    let name = if row.flags.is_empty() {
        name
    } else {
        div()
            .flex()
            .items_center()
            .gap(FLAG_GAP)
            .child(name.min_w(0.0))
            .child(flags(row.flags))
    };
    let iconless = matches!(row.icon, RowIcon::None) && compact;
    let node =
        div()
            .flex()
            .items_center()
            .flex_none()
            .h(height)
            .px(10.0)
            .justify_start()
            .gap(12.0)
            .when(!iconless, |node| node.child(row_icon(row.icon, slot_w)))
            .child(div().flex_1().min_w(0.0).col().child(name).when(
                !row.detail.is_empty(),
                |words| {
                    words.child(
                        div()
                            .text_size(SMALL_SIZE)
                            .color(SUBTEXT1)
                            .when(row.detail_mono, Node::mono)
                            .truncate()
                            .child(text(row.detail)),
                    )
                },
            ))
            .children(
                row.mark
                    .map(|(path, tint)| div().flex_none().child(glyph(path, ROW_MARK, tint))),
            )
            .children(row.trail.into_iter().map(trail_node))
            .on_click(row.on_click)
            .on_hover(row.on_hover);
    if row.selected {
        node
    } else {
        node.hover(ROW_RADIUS)
    }
}

/// Over the whole room of the results: `empty`, or that `query` matches none of them.
fn nothing(empty: EmptyView, query: &str, glyph: Option<PathBuf>, unmatched: SharedString) -> Node {
    let view = if query.is_empty() {
        empty
    } else {
        EmptyView::new(glyph, format!("Nothing matches “{query}”"), unmatched)
    };
    div()
        .absolute()
        .inset(0.0)
        .col()
        .justify_center()
        .when(!view.title.is_empty(), |room| room.child(self::empty(view)))
}

fn row_icon(icon: RowIcon, slot_w: f32) -> Node {
    let slot = div()
        .w(slot_w)
        .h(SEARCH_SLOT_H)
        .flex()
        .items_center()
        .justify_center()
        .flex_none();
    match icon {
        RowIcon::Image(path) => slot.child(node::picture(
            crate::picture::Picture::File(path),
            SEARCH_ICON,
        )),
        RowIcon::Tinted(path, tint) => slot.child(washed(path, tint)),
        RowIcon::Swatch(rgb) => slot.child(
            div()
                .size(SEARCH_ICON)
                .bg(color(rgb), ROW_RADIUS)
                .outline(tinted(SURFACE1, CARD_BORDER_ALPHA), ROW_RADIUS),
        ),
        RowIcon::Picture(path) if slot_w > SEARCH_ICON => slot.child(
            div()
                .size_full()
                .p(3.0)
                .bg(tinted(TINT, HOVER_ALPHA), BADGE_RADIUS)
                .child(node::picture(crate::picture::Picture::File(path), 0.0).size_full()),
        ),
        RowIcon::Picture(path) => slot.child(
            node::picture(crate::picture::Picture::File(path), 0.0)
                .size(SEARCH_ICON)
                .rounded(BADGE_RADIUS),
        ),
        RowIcon::None => slot,
    }
}

fn search_preview(preview: SearchPreview, width: f32, height: f32) -> Node {
    let titled = preview.tag.is_some()
        || !preview.chips.is_empty()
        || !preview.detail.is_empty()
        || preview.mark.is_some();
    let heading = titled.then(|| {
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(8.0)
            .children(preview.tag.map(chip))
            .children(preview.chips.into_iter().map(chip))
            .child(
                div()
                    .flex_1()
                    .min_w(0.0)
                    .truncate()
                    .text_size(SMALL_SIZE)
                    .color(SUBTEXT1)
                    .child(moving(preview.detail)),
            )
            .children(
                preview
                    .mark
                    .map(|(path, tint)| div().flex_none().child(glyph(path, HEADING_MARK, tint))),
            )
    });
    let content = match preview.content {
        Preview::Text(words) => div().text_size(TEXT_SIZE).child(text(words)),
        Preview::Picture(path) => node::picture(crate::picture::Picture::File(path), 0.0)
            .size_full()
            .rounded(BADGE_RADIUS),
        Preview::Code(view) => records::code(view).flex_1(),
        Preview::Link {
            glyph: mark,
            color: tint,
            site,
            address,
        } => div()
            .col()
            .gap(10.0)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(10.0)
                    .children(mark.map(|path| washed(path, tint)))
                    .child(
                        div()
                            .min_w(0.0)
                            .truncate()
                            .text_size(TITLE_SIZE)
                            .weight(SEMIBOLD)
                            .child(text(site)),
                    ),
            )
            .child(
                div()
                    .px(records::CODE_PAD_X + 2.0)
                    .py(records::CODE_PAD_Y + 2.0)
                    .bg(tinted(CRUST, records::GROUND_ALPHA), CONTROL_RADIUS)
                    .mono()
                    .text_size(records::CODE_SIZE)
                    .color(tint)
                    .child(text(address)),
            ),
        Preview::Swatch { color: rgb, values } => div()
            .flex_1()
            .col()
            .gap(12.0)
            .child(
                div()
                    .flex_1()
                    .bg(color(rgb), CONTROL_RADIUS)
                    .outline(tinted(SURFACE1, CARD_BORDER_ALPHA), CONTROL_RADIUS),
            )
            .child(
                div()
                    .flex_none()
                    .col()
                    .gap(3.0)
                    .text_size(SMALL_SIZE)
                    .children(values.into_iter().map(|(label, value)| {
                        div()
                            .flex()
                            .child(
                                div()
                                    .w(VALUE_LABEL_W)
                                    .flex_none()
                                    .color(SUBTEXT1)
                                    .child(text(label)),
                            )
                            .child(div().mono().child(text(value).nowrap()))
                    })),
            ),
        Preview::Files(rows) => div().col().gap(2.0).children(rows.into_iter().map(|row| {
            div()
                .flex()
                .items_center()
                .gap(10.0)
                .h(SEARCH_SLOT_H)
                .px(6.0)
                .child(row_icon(row.icon, SEARCH_ICON))
                .child(
                    div()
                        .min_w(0.0)
                        .truncate()
                        .text_size(TEXT_SIZE)
                        .child(text(row.name)),
                )
                .child(div().flex_1().min_w(8.0))
                .child(
                    div()
                        .flex_none()
                        .text_size(SMALL_SIZE)
                        .color(SUBTEXT1)
                        .child(text(row.place).nowrap()),
                )
        })),
        Preview::Keys {
            keys,
            name,
            values,
            members,
        } => {
            let stage = div()
                .flex_none()
                .col()
                .items_center()
                .justify_center()
                .gap(KEYS_STAGE_GAP)
                .py(KEYS_STAGE_PAD)
                .px(10.0)
                .bg(tinted(CRUST, records::GROUND_ALPHA), CONTROL_RADIUS)
                .depth(Depth::Sunken, CONTROL_RADIUS)
                .child(keycaps(keys, true))
                .child(
                    div()
                        .max_w(KEYS_NAME_W)
                        .truncate()
                        .text_size(HEADING_SIZE)
                        .weight(SEMIBOLD)
                        .child(moving(name)),
                );
            let about = if members.is_empty() {
                div()
                    .flex_none()
                    .col()
                    .gap(3.0)
                    .text_size(SMALL_SIZE)
                    .children(values.into_iter().map(|(label, value)| {
                        div()
                            .flex()
                            .child(
                                div()
                                    .w(KEYS_LABEL_W)
                                    .flex_none()
                                    .color(SUBTEXT1)
                                    .child(text(label)),
                            )
                            .child(div().flex_1().min_w(0.0).mono().child(text(value)))
                    }))
            } else {
                div()
                    .flex_1()
                    .scrolls("search-keys-members")
                    .soft_edges()
                    .child(div().col().gap(6.0).children(members.into_iter().map(
                        |(keys, does)| {
                            div()
                                .flex()
                                .items_center()
                                .gap(14.0)
                                .child(keycaps(keys, false))
                                .child(
                                    div()
                                        .min_w(0.0)
                                        .truncate()
                                        .mono()
                                        .text_size(SMALL_SIZE)
                                        .color(SUBTEXT1)
                                        .child(text(does)),
                                )
                        },
                    )))
            };
            div()
                .flex_1()
                .col()
                .gap(KEYS_STAGE_GAP)
                .child(stage)
                .child(about)
        }
        Preview::Empty => div(),
    };
    let row = |buttons: Vec<IconButton>| ButtonRow {
        lead: None,
        buttons,
        compact: false,
        indent: 0.0,
        menu: None,
        end: false,
        fill: false,
        labels: false,
    };
    let actions = (!preview.buttons.is_empty() || !preview.end.is_empty()).then(|| {
        div()
            .flex_none()
            .flex()
            .items_center()
            .child(buttons_shown(row(preview.buttons), true))
            .child(div().flex_1().min_w(BUTTON_GAP))
            .child(buttons_shown(row(preview.end), true))
    });
    card_surface()
        .w(width)
        .h(height)
        .flex_none()
        .p(CARD_PAD)
        .col()
        .gap(12.0)
        .children(heading)
        .child(div().flex_1().min_h(0.0).clip().col().child(content))
        .children(actions)
}
