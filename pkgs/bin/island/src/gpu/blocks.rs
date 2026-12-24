//! Every panel block as a tree of [`Node`]s.

use std::{collections::HashMap, path::PathBuf, rc::Rc};

use chrono::{Datelike, Duration, Local, Months, NaiveDate};

use super::{
    accordion,
    depth::{self, Depth},
    node::{self, BOLD, MEDIUM, Node, Painting, Rest, SEMIBOLD, div, glyph, moving, text},
    panel::{
        BODY, Countdown, Easing, GROW_COMING, GROW_LEAVING, GROW_SHEET, PulseKind, frame_anchor,
        opener_anchor,
    },
    records,
    renderer::Sprite,
    widget::{color_alpha, tinted},
};
use crate::{
    bar::tabs_width,
    components::{
        actions::Actions,
        badge::Mark,
        button::{ACTION_H, ACTION_W, FILL_SPRING, ICON_BUTTON, KNOB_SPRING, POP_DIP, STRIP_GLYPH},
        calendar::{CalendarView, MOST_DOTS},
        card::{self, FrameView, Look, RAISED_GAP, RAISED_PAD, Size, Title},
        dropdown::Dropdown,
        empty::EmptyView,
        gallery::{self, GalleryView},
        input::{CARET, InputView},
        item::{self, HEADLINE_H, Item, LEAD_GAP, Lead, MESSAGE_GAP, OVERLINE_H, Tint, Trail},
        keycap::{Keycap, Keys},
        list::ROWS,
        meter::{Meter, Shape},
        player::{Cover, PlayerView, Stopped, Toggle},
        prompt::PromptView,
        route::{Progress as RouteProgress, ROUTE_H, Stop, StopState},
        search::{
            POINTED_SPRING, Preview, RowIcon, SECTION_SHARE, SELECTION_SPRING, SearchPreview,
            SearchRow, SearchView, Sheet, SheetCard, SheetRow,
        },
        segments,
        slider::{self as slider_fill, Bars, HIT_H, OnChange, Slider, SliderLabel, TRACK_H},
        tabs::{PILL_SPRING, TabLabel},
        text::{BODY_LINE, BODY_SIZE, Style as TextStyle, Text, Tone},
        tile::{self, Drive, Entry, EntryLead, Part, Tile, Volume},
    },
    math::{color, mixed},
    panel::PLACED_MARGIN,
    panel::{
        ActionTile, Block, Button, ButtonRow, Chip, Grow, Handler, Header, HeaderLead, Hero,
        IconButton, Listed, Pages, PanelView, Passing, Placed, RowLead, SharedString, Split, Views,
        Warning,
    },
    stage::{CONTENT_IN, CONTENT_OUT},
    theme::{
        ACCENT, ACCENT_TINT_ALPHA, CARD_ALPHA, CARD_BORDER_ALPHA, CONTROL_ALPHA, CRITICAL, CRUST,
        GREEN, HOVER_ALPHA, NOTIFICATION_ALPHA, ON_ACCENT, OVERLAY0, OVERLAY1, OVERLAY2, PEACH,
        POPOVER_OPACITY, RED, SELECTED_ALPHA, SUBTEXT1, SURFACE, SURFACE_BORDER_ALPHA, SURFACE1,
        TEXT, TINT, TRACK_ALPHA, YELLOW, lifted, with_alpha,
    },
    ui::{
        BLOCK_GAP, CARD_PAD, CONTROL_H, CONTROL_RADIUS, FIGURE_SIZE, HEADER_GAP, HEADER_H,
        HEADING_SIZE, INSET, PANEL_RADIUS, SMALL_SIZE, STRIP_PAD, TEXT_SIZE, TIGHT_INSET,
        TITLE_SIZE,
    },
};

pub(super) const ROW_RADIUS: f32 = 8.0;
/// The pulse before a header's status while it is under way.
const STATUS_DOT: f32 = 7.0;
/// Between the rows of [`Block::Rows`].
const ROWS_GAP: f32 = 2.0;
/// Between one of [`Block::Staggered`]'s blocks starting to rise and the next.
const STAGGER: std::time::Duration = std::time::Duration::from_millis(60);
/// How thick a [`Block::Bar`] is.
const PROGRESS_H: f32 = 8.0;
pub(super) const BADGE_RADIUS: f32 = 6.0;
pub(super) const PILL: f32 = 1.0e4;
pub(super) const CAPTION: f32 = 12.0;
const FACT_LEADING: f32 = 1.3;
const HERO_LEADING: f32 = 1.4;
const HERO_LEAD_GAP: f32 = 14.0;
const SWITCH_GAP: f32 = 8.0;
const SWITCHES_PER_ROW: usize = 4;
const COMPACT_GAP: f32 = 6.0;
const BUTTON_GAP: f32 = 8.0;
/// A button sharing a row's width, such as one of two choices ending something.
const FILL_BUTTON_H: f32 = 34.0;
const LEAD: f32 = 40.0;
const AMOUNT_W: f32 = 40.0;
const STRIP_ICON_W: f32 = 32.0;
const STRIP_ICON_H: f32 = 28.0;
const ICON_GLYPH: f32 = 18.0;
/// Beside a button's label.
const LABELLED_GLYPH: f32 = 16.0;
const LARGE_H: f32 = 42.0;
const LARGE_GLYPH: f32 = 20.0;
const LARGE_PAD: f32 = 12.0;
const DIM_ALPHA: u8 = 0x8c;
const URGENT_ALPHA: u8 = 0xb3;
const STRIP_TAB_H: f32 = 28.0;
const STRIP_TAB_GAP: f32 = 2.0;
const STRIP_TAB_PAD: f32 = 14.0;
const COUNT_GAP: f32 = 7.0;
const COUNT_SIZE: f32 = 12.0;
/// Before a strip tab's label, such as whether a player plays.
const STRIP_DOT: f32 = 6.0;
const STRIP_DOT_GAP: f32 = 6.0;
const STRIP_CHEVRON: f32 = 14.0;
const BADGE_CHEVRON: f32 = 12.0;
const STRIP_CHEVRON_GAP: f32 = 6.0;
const CHECK: f32 = 14.0;
/// Under a strip pill's glass, so the sunken track does not show through it.
pub(super) const PILL_BASE_ALPHA: u8 = 0xb8;
/// Under a pill's glass where no track lies beneath it.
const TABS_BASE_ALPHA: u8 = 0x0d;
/// A button beside a strip.
const PROUD_ALPHA: u8 = 0x12;
const STRIP_DIVIDER_ALPHA: u8 = 0x8c;
const STRIP_DIVIDER_LIGHT_ALPHA: u8 = 0x12;
const TAB_W: f32 = 96.0;
const GLYPH_TAB_W: f32 = 48.0;
const TAB_GAP: f32 = 4.0;
const PAD: f32 = 14.0;
const PART_GAP: f32 = 9.0;
const CHART_H: f32 = 40.0;
const TALL_CHART_H: f32 = 56.0;
const LABEL_W: f32 = 70.0;
const VALUE_W: f32 = 64.0;
const CORE_COLUMNS: usize = 16;
const CORE_GAP: f32 = 3.0;
const ENTRY_BLEED: f32 = 8.0;
const ENTRY_GLYPH: f32 = 16.0;
const CHOSEN_ALPHA: u8 = 0x26;
/// The light a step's card takes from its corner, in its state's color.
const STEP_WASH_ALPHA: u8 = 0x5c;
/// A reached step's bar, full but calmer than one filling.
const DONE_BAR_ALPHA: u8 = 0x8c;
/// What is under way on a step's bar, behind what is done.
const RUNNING_BAR_ALPHA: u8 = 0x66;
/// The light under the step under way.
const OPEN_SIZE: f32 = 24.0;
const TITLE_GLYPH: f32 = 16.0;
const NOTE_PAD: f32 = 14.0;
/// A note held to a width keeps room for a second line.
const HELD_NOTE_LINE: f32 = 20.0;
const PASSING_GAP: f32 = 96.0;
/// Between two of [`Block::Pages`] as they slide.
const PAGE_GAP: f32 = 24.0;
/// A card holding a group of controls or rows.
pub(super) const GROUP_RADIUS: f32 = ROW_RADIUS + STRIP_PAD;
/// How strongly a view growing out of a card carries the card's colour, as the card shows it.
const GROW_WASH_ALPHA: u8 = 0x2e;

pub(super) fn surface_fill(active: bool) -> [f32; 4] {
    color_alpha(if active {
        with_alpha(ACCENT, ACCENT_TINT_ALPHA)
    } else {
        with_alpha(SURFACE1, CONTROL_ALPHA)
    })
}

fn track() -> [f32; 4] {
    tinted(TINT, TRACK_ALPHA / 2)
}

fn hairline() -> [f32; 4] {
    tinted(SURFACE1, 0x59)
}

/// A clickable surface, centring what it holds.
pub(super) fn control(rest: Option<Rest>, radius: f32) -> Node {
    let node = div().flex().items_center().justify_center().hover(radius);
    match rest {
        Some(rest) => node.rest(rest, radius),
        None => node,
    }
}

/// What a control rests on: raised glass, lit in the accent while `active`.
pub(super) fn resting(active: bool) -> Rest {
    if active {
        Rest::Lit(ACCENT)
    } else {
        Rest::Raised
    }
}

/// A popover's own surface, nearly solid over what is under it.
pub(super) fn card_fill(radius: f32) -> Node {
    div()
        .bg(
            color(SURFACE).map(|channel| channel * POPOVER_OPACITY),
            radius,
        )
        .outline(tinted(SURFACE1, SURFACE_BORDER_ALPHA), radius)
}

pub(super) fn card_surface() -> Node {
    div().card(PANEL_RADIUS)
}

pub fn mark(mark: &Mark, size: f32, fill: f32, key: &str) -> Node {
    let picture = (size * fill).round();
    match mark {
        Mark::Glyph(path, tint) => glyph(path.clone(), (size * 0.56).round(), *tint),
        Mark::Image(path) => node::picture(crate::picture::Picture::File(path.clone()), picture),
        Mark::Picture(source, true) => node::picture(source.clone(), picture)
            .cover()
            .rounded(CONTROL_RADIUS),
        Mark::Picture(source, false) => node::picture(source.clone(), picture),
        Mark::Letter(name, tint) | Mark::Key(name, tint) => div()
            .size(picture)
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .bg(color(*tint), CONTROL_RADIUS)
            .text_size((picture * 0.45).round())
            .weight(SEMIBOLD)
            .color(ON_ACCENT)
            .child(text(
                name.chars()
                    .next()
                    .map(|first| match mark {
                        Mark::Key(..) => first.to_string(),
                        _ => first.to_uppercase().to_string(),
                    })
                    .unwrap_or_default(),
            )),
        Mark::Choice { picked, many, .. } => choice(*picked, *many, (picture * 0.9).round()),
        Mark::Drawn(draw) => node::drawing(format!("{key}-mark"), draw(size)),
        Mark::Ring {
            fraction,
            color: tint,
            value,
            ..
        } => ring(size, *fraction, *tint)
            .flex()
            .col()
            .items_center()
            .justify_center()
            .child(
                div()
                    .text_size(18.0)
                    .weight(SEMIBOLD)
                    .leading(1.15)
                    .child(moving(value.clone())),
            ),
        Mark::Marked(inner, path, tint, share) => {
            let disc = (size * share).round();
            let hang = -(size * 0.14).round();
            div()
                .size(size)
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .child(self::mark(inner, size, fill, key))
                .child(
                    div()
                        .absolute()
                        .right(hang)
                        .bottom(hang)
                        .size(disc + 4.0)
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(color(crate::theme::SURFACE), PILL)
                        .child(glyph(path.clone(), (disc * 0.66).round(), *tint)),
                )
        }
        Mark::Pulsing(inner) => self::mark(inner, size, fill, key).pulsing(),
    }
}

fn choice(picked: bool, many: bool, side: f32) -> Node {
    let radius = if many { BADGE_RADIUS } else { PILL };
    let lit = f32::from(u8::from(picked));
    div()
        .size(side)
        .flex_none()
        .child(
            div()
                .absolute()
                .inset(0.0)
                .outline(tinted(OVERLAY1, 0xb3), radius)
                .eases(Easing::Strength, 1.0 - lit, CONTENT_IN),
        )
        .child(
            div()
                .absolute()
                .inset(0.0)
                .flex()
                .items_center()
                .justify_center()
                .bg(color(ACCENT), radius)
                .child(if many {
                    text("✓").color(ON_ACCENT).text_size(side * 0.7)
                } else {
                    div().size(side * 0.4).bg(color(ON_ACCENT), PILL)
                })
                .eases(Easing::Strength, lit, CONTENT_IN),
        )
}

/// Filled from the top, clockwise, with the middle left for what it holds.
pub fn ring(side: f32, fraction: f32, tint: u32) -> Node {
    const STROKE: f32 = 7.0;
    let fraction = fraction.clamp(0.0, 1.0);
    let whole = [0.0, 0.0, side, side];
    div()
        .size(side)
        .flex_none()
        .child(
            node::sprites(vec![Sprite::arc(whole, STROKE, 0.0, 1.0, track())])
                .absolute()
                .left(0.0)
                .top(0.0),
        )
        .child(
            node::sprites(vec![Sprite::arc(whole, STROKE, 0.0, fraction, color(tint))])
                .absolute()
                .left(0.0)
                .top(0.0)
                .eases(Easing::Arc, fraction, CONTENT_IN),
        )
}

/// A list opened from an anchored chip, with what closes it.
pub struct Popover {
    pub anchor: SharedString,
    pub list: Node,
    pub on_toggle: Handler,
    /// Under the anchor with their right edges together; otherwise over it, centred.
    pub drops: bool,
    pub open: bool,
    /// What the chip it grows from says, and whether that is drawn as a strip.
    pub label: Option<(SharedString, bool)>,
}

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

/// How a chip looks at rest: its fill and border, or none for raised glass, its corners and its
/// depth.
pub fn chip_look(strip: bool) -> (Option<([f32; 4], [f32; 4])>, f32, Option<Depth>) {
    if strip {
        (
            Some((tinted(TINT, PROUD_ALPHA), [0.0; 4])),
            ROW_RADIUS + STRIP_PAD,
            Some(Depth::Proud),
        )
    } else {
        (None, BADGE_RADIUS, None)
    }
}

pub struct Blocks<'a, 'b> {
    pub painting: &'a mut Painting<'b>,
    pub popovers: Vec<Popover>,
    /// A card asking for something, over all of the panel.
    pub prompt: Option<PromptView>,
    /// How wide the island is now.
    pub island_w: f32,
    /// A view is sliding out for another, so the panel changes every frame.
    pub sliding: bool,
    /// What was chosen on each dropdown when it last stood open, so it leaves as it stood.
    pub chosen: HashMap<SharedString, Option<usize>>,
    /// A view growing out of a part of the one it replaces, and how far.
    pub grow: Option<(Grow, f32)>,
    /// The glyphs a dropdown's chip opens with and its chosen row is marked by.
    pub chevron: Option<PathBuf>,
    pub check: Option<PathBuf>,
}

impl Blocks<'_, '_> {
    /// `max` is the most room it may take, across and down.
    pub fn panel(&mut self, mut view: PanelView, min_w: f32, max: (f32, f32)) -> Node {
        let inset = match view.header {
            Header::None => TIGHT_INSET,
            _ => INSET,
        };
        // Under the panel's own tabs, a page's row and what is under it pass, and the tabs stay.
        let paged = !matches!(view.header, Header::Views(_));
        let passing = match (&mut view.header, view.blocks.first_mut()) {
            (Header::Views(views), _) | (_, Some(Block::Views(views))) => views.passing.take(),
            _ => None,
        };
        let mut header = match std::mem::replace(&mut view.header, Header::None) {
            Header::Tabs => Some(div().h(HEADER_H).flex_none().min_w(tabs_width().ceil())),
            Header::Path(path) => Some(path_header(path)),
            Header::Views(views) => Some(self.views_header(views)),
            Header::None => None,
        };
        let mut blocks = view.blocks;
        if let Some(at) = blocks
            .iter()
            .rposition(|block| matches!(block, Block::Prompt(_)))
            && let Block::Prompt(prompt) = blocks.remove(at)
        {
            self.prompt = Some(prompt);
        }
        let foot_at = blocks
            .iter()
            .rposition(|block| matches!(block, Block::Input(_)));
        let foot = foot_at.map_or_else(Vec::new, |at| blocks.split_off(at));
        let foot = self.all(foot, "foot");
        let views = matches!(blocks.first(), Some(Block::Views(_)))
            .then(|| self.block(blocks.remove(0), "page-views"));
        let column = div()
            .col()
            .gap(BLOCK_GAP)
            .children(self.all(blocks, "block"));
        // The tabs stay as what is under them scrolls.
        let under_tabs = view.scroll && views.is_some();
        let content = match views {
            Some(views) => div()
                .col()
                .gap(BLOCK_GAP)
                .when(under_tabs, |content| content.min_h(0.0))
                .child(views.flex_none())
                .child(column.when(under_tabs, |column| {
                    column.min_h(0.0).scrolls(BODY).soft_edges()
                })),
            None => column,
        };
        let content = match passing {
            Some(Passing {
                grow: Some(grow),
                blocks,
                at,
                views,
                width,
                ..
            }) => {
                self.sliding = true;
                let room = self.island_w - 2.0 * inset;
                let leaving_w = width.get().unwrap_or(room);
                width.set(Some(leaving_w));
                let with_header = |header: Option<Node>, page: Node| match header {
                    Some(header) => div()
                        .col()
                        .child(header)
                        .child(
                            div()
                                .h(if paged { BLOCK_GAP } else { HEADER_GAP })
                                .flex_none(),
                        )
                        .child(page),
                    None => page,
                };
                let popovers = self.popovers.len();
                let leaving_header = views.map(|views| {
                    if paged {
                        self.views_row(*views)
                    } else {
                        self.views_header(*views)
                    }
                });
                self.popovers.truncate(popovers);
                let leaving_blocks = div()
                    .col()
                    .gap(BLOCK_GAP)
                    .children(self.all(blocks, "passing"));
                let wash = grow
                    .tint
                    .map_or([0.0; 4], |tint| tinted(tint, GROW_WASH_ALPHA));
                // The card it grows as, under what it holds; the grow finds it by its name.
                let held = |page: Node, grows: bool| {
                    let held = div().col();
                    if grows {
                        held.child(
                            card_surface()
                                .absolute()
                                .inset(0.0)
                                .wash(wash, PANEL_RADIUS)
                                .anchor(GROW_SHEET),
                        )
                        .child(page)
                    } else {
                        held.child(page)
                    }
                };
                let leaving = held(with_header(leaving_header, leaving_blocks), grow.back)
                    .absolute()
                    .top(0.0)
                    .left_share(0.5)
                    .ml((-leaving_w / 2.0).round())
                    .w(leaving_w)
                    .inert()
                    .anchor(GROW_LEAVING);
                let coming = held(
                    with_header(header.take_if(|_| !paged), content.named("page")),
                    !grow.back,
                )
                .anchor(GROW_COMING);
                self.grow = Some((grow.clone(), at));
                let cover = (at < SETTLED).then(settling);
                if grow.back {
                    div().child(coming).child(leaving).children(cover)
                } else {
                    div().child(leaving).child(coming).children(cover)
                }
            }
            Some(passing) => {
                self.sliding = true;
                let side = if passing.rightwards { 1.0 } else { -1.0 };
                let room = self.island_w - 2.0 * inset;
                let width = passing.width.get().unwrap_or(room);
                passing.width.set(Some(width));
                let travel = width.max(room) + PASSING_GAP;
                let leaving = self.all(passing.blocks, "passing");
                div()
                    .child(
                        div()
                            .left(((1.0 - passing.at) * side * travel).round())
                            .child(content),
                    )
                    .child(
                        div()
                            .absolute()
                            .top(0.0)
                            .left_share(0.5)
                            .ml((-width / 2.0 - passing.at * side * travel).round())
                            .w(width)
                            .col()
                            .gap(BLOCK_GAP)
                            .children(leaving)
                            .child(settling()),
                    )
            }
            None => content.named("page"),
        };
        let body = if under_tabs {
            div().flex_1().min_h(0.0).col().child(content)
        } else if view.scroll {
            div()
                .flex_1()
                .min_h(0.0)
                .scrolls(BODY)
                .soft_edges()
                .child(content)
        } else {
            div().flex_none().child(content)
        };
        div()
            .col()
            .min_w(min_w)
            .max_w(max.0)
            .when(view.scroll, |panel| panel.max_h(max.1))
            .p(inset)
            .when(header.is_some(), |panel| {
                panel
                    .children(header)
                    .child(div().h(HEADER_GAP).flex_none())
            })
            .child(body)
            .when(!foot.is_empty(), |panel| {
                panel
                    .child(div().h(BLOCK_GAP).flex_none())
                    .child(div().flex_none().col().gap(BLOCK_GAP).children(foot))
            })
    }

    pub(super) fn all(&mut self, blocks: Vec<Block>, at: &str) -> Vec<Node> {
        blocks
            .into_iter()
            .enumerate()
            .map(|(index, block)| self.block(block, &format!("{at}-{index}")))
            .collect()
    }

    pub fn block(&mut self, block: Block, at: &str) -> Node {
        match block {
            Block::Card(title, size, blocks) => self.card(title, size, blocks, at),
            Block::Row(gap, blocks) => div().flex().gap(gap).children(self.all(blocks, at)),
            Block::Columns(Split::Balanced, blocks) => self.balanced(blocks, at),
            Block::Columns(Split::Lead { width, height }, blocks) => {
                let columns =
                    self.all(blocks, at)
                        .into_iter()
                        .enumerate()
                        .map(|(index, column)| {
                            let cell = div().h(height).min_w(0.0).col().child(column.h_full());
                            if index == 0 {
                                cell.w(width).flex_none()
                            } else {
                                cell.flex_1()
                            }
                        });
                div().flex().gap(card::GAP).children(columns)
            }
            Block::Columns(Split::Trail { width }, blocks) => {
                let last = blocks.len().saturating_sub(1);
                let rule = tinted(SURFACE1, CARD_BORDER_ALPHA);
                let cells = self
                    .all(blocks, at)
                    .into_iter()
                    .enumerate()
                    .map(|(index, cell)| {
                        if index == last {
                            div()
                                .w(width)
                                .flex_none()
                                .flex()
                                .gap(INSET)
                                .child(div().w(1.0).flex_none().bg(rule, 0.0))
                                .child(div().flex_1().min_w(0.0).col().justify_center().child(cell))
                        } else {
                            div().flex_1().min_w(0.0).col().child(cell)
                        }
                    });
                div().flex().gap(INSET).children(cells)
            }
            Block::Grid(columns, [across, down], blocks) => {
                let cells = self
                    .all(blocks, at)
                    .into_iter()
                    .map(|cell| div().min_w(0.0).col().child(cell));
                div().grid(columns).gap(across).gap_y(down).children(cells)
            }
            Block::Scrolled(key, height, blocks) => {
                let held = self.all(blocks, at);
                div()
                    .h(height)
                    .flex_none()
                    .scrolls(key)
                    .soft_edges()
                    .child(div().col().gap(RAISED_GAP).children(held))
            }
            Block::Pages(pages) => self.pages(pages, at),
            Block::Rows(blocks) => div()
                .col()
                .gap(ROWS_GAP)
                .glides()
                .children(self.all(blocks, at)),
            Block::Staggered { glides, blocks } => div()
                .col()
                .gap(BLOCK_GAP)
                .when(glides, Node::glides)
                .children(
                    self.all(blocks, at)
                        .into_iter()
                        .enumerate()
                        .map(|(index, node)| node.rises_after(STAGGER * index as u32)),
                ),
            Block::Rule => div()
                .flex_none()
                .h(1.0)
                .bg(tinted(SURFACE1, CARD_BORDER_ALPHA), 0.0),
            Block::Bar(parts) => records::parts_bar(parts, PROGRESS_H),
            Block::Chips(chips) => div().wrap().gap(6.0).children(chips.into_iter().map(chip)),
            Block::Divided(blocks) => {
                let rule = tinted(SURFACE1, CARD_BORDER_ALPHA);
                let cells =
                    self.all(blocks, at)
                        .into_iter()
                        .enumerate()
                        .flat_map(|(index, cell)| {
                            let parting =
                                (index > 0).then(|| div().w(1.0).flex_none().bg(rule, 0.0));
                            parting.into_iter().chain([div()
                                .flex_1()
                                .min_w(0.0)
                                .px(DIVIDED_PAD)
                                .col()
                                .child(cell)])
                        });
                div().flex().children(cells)
            }
            Block::Item(item, blocks) => {
                let under = self.all(blocks, at);
                self.item(item, under, at)
            }
            Block::Accordion(view) => self.accordion(view, at),
            Block::Unfolding(view) => self.unfolding(view, at),
            Block::Heading(view) => self.heading(view),
            Block::Picks(view) => accordion::picks(view),
            Block::Swatches(view) => accordion::swatches(view),
            Block::Frame(view, blocks) => {
                let held = self.all(blocks, at);
                frame(view, held)
            }
            Block::Placed(placed) => self.placed(placed, at),
            Block::Slider(view) => slider(view),
            Block::Segments(level, hold) => segments_row(level, hold),
            Block::Text(content) => text_block(&content),
            Block::Calendar(view) => calendar(view),
            Block::Meter(view) => meter(view),
            Block::Meters(columns, meters) => meters_row(columns, meters),
            Block::Player(view) => self.player(view),
            Block::Board(columns) => board(columns),
            Block::Buttons(row) => self.buttons(row, at),
            Block::Hero(view) => hero(view, at),
            Block::Views(views) => self.views_row(views),
            Block::Actions(tiles) => div().flex().gap(card::GAP).children(
                tiles
                    .into_iter()
                    .map(|tile| div().grow(1.0).min_w(0.0).col().child(action(tile))),
            ),
            Block::Switches(tiles) => {
                let mut tiles = tiles.into_iter().peekable();
                let mut rows = Vec::new();
                while tiles.peek().is_some() {
                    let row: Vec<Node> = (0..SWITCHES_PER_ROW)
                        .map(|_| {
                            let cell = div().flex_1().min_w(0.0).col();
                            match tiles.next() {
                                Some(tile) => cell.child(action(tile)),
                                None => cell,
                            }
                        })
                        .collect();
                    rows.push(div().flex().gap(SWITCH_GAP).children(row));
                }
                div().col().gap(SWITCH_GAP).children(rows)
            }
            Block::Warnings(warnings) => div()
                .wrap()
                .gap(8.0)
                .children(warnings.into_iter().map(warning)),
            Block::Chart(view) => div()
                .h(view.height)
                .child(node::chart(view.series, view.phase).size_full()),
            Block::Tiles(tiles) => div().flex().gap(8.0).children(tiles.into_iter().map(pick)),
            Block::Empty(view) => empty(view),
            Block::Search(view) => self.search(view),
            Block::Gallery(view) => gallery(view),
            Block::Input(view) => input(view),
            Block::Code(view) => records::code(view),
            Block::Transcript(view) => records::transcript(view),
            Block::Timeline(view) => records::timeline(view),
            Block::Route(stops) => route(stops),
            Block::Ledger(view) => records::ledger(view, at),
            Block::Table(view) => records::table(view),
            Block::Prompt(_) => div(),
        }
    }

    fn card(&mut self, title: Option<Title>, size: Size, blocks: Vec<Block>, at: &str) -> Node {
        let children = self.all(blocks, at);
        card_surface()
            .w(size.width())
            .flex_none()
            .clip()
            .p(CARD_PAD)
            .col()
            .gap(12.0)
            .children(title.map(card_title))
            .children(children)
    }

    /// The taller column as short as it can be, each keeping the cards' order.
    fn balanced(&mut self, blocks: Vec<Block>, at: &str) -> Node {
        let cards: Vec<Node> = blocks
            .into_iter()
            .enumerate()
            .map(|(index, block)| self.block(block, &format!("{at}-{index}")))
            .collect();
        let heights: Vec<f32> = cards
            .iter()
            .map(|card| self.painting.measure(card, None).1 + card::GAP)
            .collect();
        let columns = card::balance_heights(&heights);
        let mut sides: [Vec<Node>; card::BALANCED] = Default::default();
        for (card, column) in cards.into_iter().zip(columns) {
            sides[column].push(card);
        }
        let level = |cards: Vec<Node>| {
            let last = cards.len().saturating_sub(1);
            cards
                .into_iter()
                .enumerate()
                .map(move |(index, card)| if index == last { card.grow(1.0) } else { card })
        };
        let [left, right] = sides;
        div()
            .flex()
            .gap(card::GAP)
            .child(div().col().gap(card::GAP).children(level(left)))
            .child(div().col().gap(card::GAP).children(level(right)))
    }

    /// At the end of an item or before its title; [`trail_node`] draws those that need nothing
    /// kept.
    fn trail(&mut self, trail: Trail) -> Node {
        match trail {
            Trail::Dropdown(picker) => self.dropdown(picker),
            Trail::Check(tick) => self.tick(tick),
            Trail::Strip(filters) => {
                self.strip(filters.tabs, filters.selected, filters.on_select, false)
            }
            other => trail_node(other),
        }
    }

    pub(super) fn item(&mut self, mut item: Item, under: Vec<Node>, at: &str) -> Node {
        let top = item.lead.as_ref().is_some_and(|lead| lead.top);
        let lead = item.lead.map(|lead| lead_node(lead, at));
        let mut trail: Vec<Node> = item
            .trail
            .into_iter()
            .map(|trail| self.trail(trail))
            .collect();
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
                        .color(SUBTEXT1)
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
                            .child(moving(item.title.clone())),
                    )
                    .children(tints(false))
                    .when(!item.detail.is_empty(), |line| {
                        line.child(
                            div()
                                .min_w(0.0)
                                .truncate()
                                .when(item.title_first, Node::flex_1)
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
                        .color(OVERLAY1)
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

    fn pages(&mut self, pages: Pages, at: &str) -> Node {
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

    fn placed(&mut self, placed: Placed, at: &str) -> Node {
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
        let blocks: Vec<Node> = placed
            .blocks
            .into_iter()
            .enumerate()
            .filter_map(|(index, (place, block))| {
                let top = if place.from_bottom {
                    placed.height - place.y - place.height
                } else {
                    place.y
                };
                if let Some((from, to)) = shown
                    && (top + place.height < from || top > to)
                {
                    return None;
                }
                let inner = self.block(block, &format!("{at}-{index}"));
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
                .soft_edges()
                .soft_within(placed.still - visible)
                .scrolls_within(placed.rewind.unwrap_or(f32::INFINITY))
                .child(content),
            None => content,
        }
    }

    fn views_header(&mut self, views: Views) -> Node {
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
                    .child(div().w(HEADER_FIELD_W).child(input(field)))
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
        header_row_with(tabs, true, lead, pick, views.buttons, icons)
    }

    fn views_row(&mut self, views: Views) -> Node {
        let lead = led(views.back, views.lead);
        let tabs = (!views.tabs.is_empty())
            .then(|| self.strip(views.tabs, views.selected, views.on_select, false));
        let pick = self.dropdowns(views.picks);
        let icons = icon_strip(views.icons);
        div()
            .min_h(HEADER_H)
            .flex()
            .items_center()
            .justify_between()
            .gap(16.0)
            .child(
                div()
                    .min_w(0.0)
                    .flex()
                    .items_center()
                    .gap(12.0)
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
                    .children(
                        views.field.map(|field| {
                            div().w(ROW_FIELD_W).mr(ROW_FIELD_GAP).child(input(field))
                        }),
                    )
                    .children(views.buttons.into_iter().map(button_node))
                    .children(icons),
            )
    }

    /// Side by side, in order; none when there are none.
    fn dropdowns(&mut self, dropdowns: Vec<Dropdown>) -> Option<Node> {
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

    fn dropdown(&mut self, dropdown: Dropdown) -> Node {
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
            Some(height) => control(None, ROW_RADIUS + STRIP_PAD)
                .bg(tinted(TINT, PROUD_ALPHA), ROW_RADIUS + STRIP_PAD)
                .depth(Depth::Proud, ROW_RADIUS + STRIP_PAD)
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
                label: Some((label, strip)),
                list: in_columns(rows),
                on_toggle: toggle,
                drops: false,
            });
        }
        chip
    }

    fn actions(&mut self, view: Actions) -> Node {
        let tint = if view.open { ACCENT } else { SUBTEXT1 };
        let button = control(Some(resting(view.open)), CONTROL_RADIUS)
            .flex_none()
            .size(CONTROL_H)
            .color(tint)
            .children(view.glyph.map(|path| glyph(path, ICON_GLYPH, tint)))
            .anchor(opener_anchor(&view.id))
            .tip(view.label)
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
                label: None,
                list: div().p(4.0).col().gap(2.0).glides().children(rows),
                on_toggle: view.on_toggle,
                drops: true,
            });
        }
        button
    }

    fn buttons(&mut self, mut row: ButtonRow, at: &str) -> Node {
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

    /// As wide as the tab strip over it makes the panel, so it sits evenly in it. Laid out by
    /// hand from its motion, as the card folds into a row and tracks are dealt on.
    fn player(&mut self, view: PlayerView) -> Node {
        const ART: f32 = 136.0;
        const ROW_ART: f32 = 48.0;
        const ROW_H: f32 = 64.0;
        const ROW_PAD: f32 = 8.0;
        const ROW_GAP: f32 = 6.0;
        const ROW_RISE: f32 = 10.0;
        const CAPTION_H: f32 = 24.0;
        const ART_GAP: f32 = 16.0;
        const ROW_ART_GAP: f32 = 12.0;
        const ROW_END: f32 = 60.0;
        const SEEK_TOP: f32 = CARD_PAD + ART + 20.0;
        const SEEK_H: f32 = 64.0;
        const TIMES_TOP: f32 = SEEK_TOP + SEEK_H + 8.0;
        const TIMES_H: f32 = 20.0;
        const CONTROLS_MID: f32 = TIMES_TOP + TIMES_H + 12.0 + 24.0;
        const CARD_H: f32 = CONTROLS_MID + 24.0 + CARD_PAD;
        const SWITCH_H: f32 = crate::components::tabs::STRIP_H;
        const TITLE_TOP: f32 = CARD_PAD + (ART - 111.0) / 2.0 + SWITCH_H + 8.0;
        const ROW_TITLE_TOP: f32 = 14.0;
        const GLOW_ALPHA: f32 = 140.0;
        const PAUSED_GLOW_ALPHA: f32 = 64.0;
        const ART_GLOW_ALPHA: f32 = 140.0;
        const PAUSED_ART: f32 = 0.8;
        const DOT: f32 = 8.0;
        const REGULAR: u16 = 400;
        /// The new cover comes in from this far to the side, turned this far.
        const DEAL_FROM: f32 = 120.0;
        const DEAL_TURN: f32 = 8.0;
        /// Each text line slides this far, the next starting this much later.
        const LINE_SLIDE: f32 = 24.0;
        const LINE_STAGGER: f32 = 0.06;
        const BADGE_DOT: f32 = 6.0;
        const BADGE_SIZE: f32 = 12.0;
        const BADGE_ALPHA: f32 = 36.0;
        const GAP: f32 = 12.0;
        let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
        let width = card::Size::Large.width().max(tabs_width().ceil());
        use crate::theme::mix;
        let fold = view.fold.clamp(0.0, 1.0);
        let live = view.live.clamp(0.0, 1.0);
        let lit = view.lit.clamp(0.0, 1.0);
        let tint = view.tint;
        /// Below this a part is gone, and is left out so nothing unseen answers the pointer.
        const GONE: f32 = 0.01;
        let card_h = lerp(CARD_H, ROW_H, fold);
        let caption_h = CAPTION_H * fold;
        let open = 1.0 - fold;
        let art_side = lerp(ART, ROW_ART, fold);
        let art_at = lerp(CARD_PAD, ROW_PAD, fold);
        let art_radius = lerp(PANEL_RADIUS, 10.0, fold);
        let meta_x = art_at + art_side + lerp(ART_GAP, ROW_ART_GAP, fold);
        let meta_w = width - meta_x - lerp(CARD_PAD, ROW_END, fold);
        let alpha = |share: f32| (share.clamp(0.0, 1.0) * 255.0).round() as u8;

        let dealt = view.leaving.is_some();
        let swap = view.swap.clamp(0.0, 1.0);
        let dir = view.dir;
        let mut covers = Vec::new();
        if let Some(leaving) = &view.leaving {
            let side = art_side * (1.0 - 0.1 * swap);
            covers.push(
                cover(leaving.cover.clone(), tint, side, art_radius, side * 0.32)
                    .absolute()
                    .left(art_at + (art_side - side) / 2.0)
                    .top(art_at + (art_side - side) / 2.0)
                    .opacity((1.0 - swap) * lerp(PAUSED_ART, 1.0, lit)),
            );
        }
        let incoming = if dealt { 1.0 - swap } else { 0.0 };
        covers.push(
            cover(
                view.cover.clone(),
                tint,
                art_side,
                art_radius,
                art_side * 0.32,
            )
            .absolute()
            .left(art_at + dir * DEAL_FROM * incoming)
            .top(art_at)
            .casts(art_radius)
            .glows(
                tinted(tint, alpha(ART_GLOW_ALPHA / 255.0 * lit * open)),
                art_radius,
            )
            .turned((dir * DEAL_TURN * incoming).to_radians())
            .opacity(lerp(PAUSED_ART, 1.0, lit)),
        );

        let leaving = view.leaving;
        let line = |words: SharedString,
                    old: Option<SharedString>,
                    index: usize,
                    top: f32,
                    size: f32,
                    weight: u16,
                    tone: u32| {
            let height = (size * 1.3).ceil();
            let holder = div()
                .absolute()
                .left(meta_x)
                .top(top)
                .w(meta_w)
                .h(height)
                .clip()
                .text_size(size)
                .weight(weight)
                .color(tone);
            match old.filter(|_| swap < 1.0) {
                Some(old) => {
                    let share = ((swap - index as f32 * LINE_STAGGER) / (1.0 - 2.0 * LINE_STAGGER))
                        .clamp(0.0, 1.0);
                    holder
                        .child(
                            div()
                                .absolute()
                                .top(0.0)
                                .left(-dir * LINE_SLIDE * share)
                                .opacity(1.0 - (share * 1.6).min(1.0))
                                .child(text(old).nowrap()),
                        )
                        .child(
                            div()
                                .absolute()
                                .top(0.0)
                                .left(dir * LINE_SLIDE * (1.0 - share))
                                .opacity((share * 1.4).min(1.0))
                                .child(text(words).nowrap()),
                        )
                }
                None => holder.child(moving(words).nowrap()),
            }
        };
        let (old_title, old_artist, old_album) = match leaving {
            Some(leaving) => (
                Some(leaving.title),
                Some(leaving.artist),
                Some(leaving.album),
            ),
            None => (None, None, None),
        };
        let title_top = lerp(TITLE_TOP, ROW_TITLE_TOP, fold);
        let title_size = lerp(FIGURE_SIZE, TEXT_SIZE, fold);
        let artist_top = title_top + (title_size * 1.3).ceil();
        let artist_size = lerp(TEXT_SIZE, SMALL_SIZE, fold);
        let lines = [
            line(
                view.title,
                old_title,
                0,
                title_top,
                title_size,
                if fold > 0.5 { MEDIUM } else { SEMIBOLD },
                TEXT,
            ),
            line(
                view.artist,
                old_artist,
                1,
                artist_top,
                artist_size,
                if fold > 0.5 { REGULAR } else { MEDIUM },
                SUBTEXT1,
            ),
            line(
                view.album,
                old_album,
                2,
                artist_top + (artist_size * 1.3).ceil() + 2.0,
                SMALL_SIZE,
                REGULAR,
                OVERLAY2,
            )
            .opacity(open),
        ];

        let header = if view.players.len() > 1 {
            let labels = view
                .players
                .into_iter()
                .map(|player| TabLabel {
                    label: player.name,
                    glyph: None,
                    count: None,
                    dot: Some(mix(OVERLAY0, GREEN, player.lit)),
                })
                .collect();
            let pick = view.on_follow.unwrap_or_else(|| Rc::new(|_, _| {}));
            div()
                .absolute()
                .top(lerp(CARD_PAD, ROW_PAD, fold))
                .right(CARD_PAD)
                .h(SWITCH_H)
                .flex()
                .items_center()
                .opacity(open)
                .child(self.strip(labels, view.followed, pick, false))
        } else {
            div()
                .absolute()
                .top(lerp(CARD_PAD, ROW_PAD, fold))
                .left(meta_x)
                .h(SWITCH_H)
                .flex()
                .items_center()
                .gap(6.0)
                .opacity(open)
                .text_size(SMALL_SIZE)
                .weight(REGULAR)
                .color(SUBTEXT1)
                .child(
                    div()
                        .size(DOT)
                        .flex_none()
                        .bg(color(mix(OVERLAY0, GREEN, lit)), PILL),
                )
                .child(moving(view.source).nowrap())
        };

        let seek = div()
            .absolute()
            .left(CARD_PAD)
            .top(SEEK_TOP)
            .w(width - 2.0 * CARD_PAD)
            .opacity(open)
            .child(slider(view.seek));
        let badge = div()
            .absolute()
            .left(0.0)
            .top(0.0)
            .h(TIMES_H)
            .flex()
            .items_center()
            .gap(6.0 * live)
            .px(8.0 * live)
            .bg(tinted(RED, alpha(BADGE_ALPHA / 255.0 * live)), PILL)
            .text_size(BADGE_SIZE)
            .weight(SEMIBOLD)
            .color(mix(SUBTEXT1, RED, live))
            .child(
                div()
                    .size(BADGE_DOT * live)
                    .flex_none()
                    .bg(color(RED), PILL),
            )
            .child(moving(view.badge).nowrap());
        let times = div()
            .absolute()
            .left(CARD_PAD)
            .top(TIMES_TOP)
            .w(width - 2.0 * CARD_PAD)
            .h(TIMES_H)
            .opacity(open)
            .text_size(SMALL_SIZE)
            .weight(REGULAR)
            .color(SUBTEXT1)
            .child(badge)
            .child(
                div()
                    .absolute()
                    .left(0.0)
                    .top(0.0)
                    .h(TIMES_H)
                    .flex()
                    .items_center()
                    .child(moving(view.start).nowrap()),
            )
            .child(
                div()
                    .absolute()
                    .right(0.0)
                    .top(0.0)
                    .h(TIMES_H)
                    .flex()
                    .items_center()
                    .child(moving(view.end).nowrap()),
            );

        let shown = |toggled: &Option<Toggle>| if toggled.is_some() { 1.0 - live } else { 0.0 };
        let (shuffle_w, repeat_w) = (TOGGLE * shown(&view.shuffle), TOGGLE * shown(&view.repeat));
        let gap_by = |side: f32| GAP * (side / TOGGLE);
        let total = shuffle_w
            + gap_by(shuffle_w)
            + 38.0
            + GAP
            + 48.0
            + GAP
            + 38.0
            + gap_by(repeat_w)
            + repeat_w;
        let mut x = (width - total) / 2.0;
        let mut controls = Vec::new();
        let placed = |node: Node, x: f32, side: f32| {
            node.absolute()
                .left(x)
                .top(CONTROLS_MID - side / 2.0)
                .opacity(open)
        };
        if let Some(toggled) = view.shuffle {
            controls.push(placed(toggle(toggled, tint, shuffle_w), x, shuffle_w));
        }
        x += shuffle_w + gap_by(shuffle_w);
        controls.push(placed(
            round(view.previous, 38.0, None, TEXT, view.on_previous),
            x,
            38.0,
        ));
        x += 38.0 + GAP;
        let play_x = x;
        x += 48.0 + GAP;
        controls.push(placed(
            round(view.next, 38.0, None, TEXT, view.on_next),
            x,
            38.0,
        ));
        x += 38.0 + gap_by(repeat_w);
        if let Some(toggled) = view.repeat {
            controls.push(placed(toggle(toggled, tint, repeat_w), x, repeat_w));
        }
        let play_side = lerp(48.0, 36.0, fold);
        let play_mid = (
            lerp(play_x + 24.0, width - ROW_PAD - 18.0, fold),
            lerp(CONTROLS_MID, ROW_H / 2.0, fold),
        );
        let glyph_tint = mix(ON_ACCENT, TEXT, fold);
        let fill = mixed(color(tint), tinted(TINT, CONTROL_ALPHA / 4), fold);
        let play = control(Some(Rest::Fill(fill)), PILL)
            .absolute()
            .left(play_mid.0 - play_side / 2.0)
            .top(play_mid.1 - play_side / 2.0)
            .size(play_side)
            .child(play_glyph(
                view.paused,
                (play_side * 0.42).round(),
                glyph_tint,
            ))
            .on_click(view.on_play);

        let wash = lerp(PAUSED_GLOW_ALPHA, GLOW_ALPHA, lit) / 255.0 * open;
        let card = div()
            .absolute()
            .left(0.0)
            .top(caption_h)
            .w(width)
            .h(card_h)
            .clip()
            .card(lerp(PANEL_RADIUS, 12.0, fold))
            .wash(tinted(tint, alpha(wash)), PANEL_RADIUS)
            .children((open > GONE).then_some(header))
            .children(lines)
            .children((open > GONE).then_some(seek))
            .children((open > GONE).then_some(times))
            .children(controls.into_iter().filter(|_| open > GONE))
            .children(covers)
            .child(play);
        let caption = div()
            .absolute()
            .left(0.0)
            .top(0.0)
            .w(width)
            .h(caption_h)
            .clip()
            .opacity(fold)
            .text_size(SMALL_SIZE)
            .color(SUBTEXT1)
            .child(text(view.caption).nowrap());
        let rows_top = caption_h + card_h + ROW_GAP;
        let count = view.stopped.len() as f32;
        let rows = view
            .stopped
            .into_iter()
            .filter(|_| fold > GONE)
            .enumerate()
            .map(|(index, row)| {
                stopped_row(row)
                    .absolute()
                    .left(0.0)
                    .w(width)
                    .top(rows_top + index as f32 * (ROW_H + ROW_GAP) + ROW_RISE * open)
                    .opacity(fold)
            });
        div()
            .w(width)
            .h(caption_h + card_h + count * (ROW_H + ROW_GAP) * fold)
            .child(caption)
            .child(card)
            .children(rows)
    }

    fn strip(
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
            let width =
                dot + label + count.map_or(0.0, |count| COUNT_GAP + count) + 2.0 * STRIP_TAB_PAD;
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
                Some(path) => node.child(glyph(path, STRIP_GLYPH, tint)).tip(tab.label),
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

fn raised_pill() -> Depth {
    Depth::Raised(tinted(SURFACE1, PILL_BASE_ALPHA))
}

fn strip_surface(node: Node) -> Node {
    let radius = ROW_RADIUS + STRIP_PAD;
    node.bg(tinted(CRUST, depth::TRACK_ALPHA), radius)
        .depth(Depth::Sunken, radius)
}

fn card_title(title: Title) -> Node {
    let open = title.open.map(|handler| {
        control(None, CONTROL_RADIUS)
            .flex_none()
            .size(OPEN_SIZE)
            .text_size(TITLE_SIZE)
            .color(SUBTEXT1)
            .lit(TEXT)
            .child(text("›"))
            .on_click(handler)
    });
    let centred = title.glyph.is_some() || open.is_some();
    div()
        .flex()
        .when(centred, Node::items_center)
        .when(!centred, |line| line.items_baseline().justify_between())
        .gap(if centred { 8.0 } else { 12.0 })
        .children(
            title
                .glyph
                .map(|(path, tint)| glyph(path, TITLE_GLYPH, tint)),
        )
        .child(
            div()
                .when(centred, |words| words.flex_1().min_w(0.0).truncate())
                .text_size(TITLE_SIZE)
                .weight(SEMIBOLD)
                .child(moving(title.text)),
        )
        .when(!title.detail.is_empty(), |line| {
            line.child(
                div()
                    .min_w(0.0)
                    .truncate()
                    .text_size(CAPTION)
                    .color(OVERLAY2)
                    .child(moving(title.detail)),
            )
        })
        .children(open)
}

/// What a row of views starts with: the way back, then what it is about.
fn led(back: Option<Handler>, lead: Option<HeaderLead>) -> Option<Node> {
    let back = back.map(|handler| {
        control(None, CONTROL_RADIUS)
            .size(HEADER_H)
            .flex_none()
            .text_size(HEADING_SIZE)
            .color(SUBTEXT1)
            .lit(TEXT)
            .tip("Back")
            .child(text("‹"))
            .on_click(handler)
    });
    match (back, lead.map(header_lead)) {
        (Some(back), Some(lead)) => Some(
            div()
                .min_w(0.0)
                .flex()
                .items_center()
                .gap(8.0)
                .child(back)
                .child(lead),
        ),
        (back, lead) => back.or(lead),
    }
}

fn header_lead(lead: HeaderLead) -> Node {
    let glyph_tint = match &lead.mark {
        Mark::Glyph(_, tint) => Some(*tint),
        Mark::Pulsing(inner) | Mark::Marked(inner, ..) => match inner.as_ref() {
            Mark::Glyph(_, tint) => Some(*tint),
            _ => None,
        },
        _ => None,
    };
    let holder = div()
        .size(lead.size)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .when_some(glyph_tint, |holder, tint| {
            holder.bg(tinted(tint, ACCENT_TINT_ALPHA), CONTROL_RADIUS)
        })
        .child(mark(
            &lead.mark,
            lead.size,
            if glyph_tint.is_some() { 0.55 } else { 1.0 },
            "header",
        ));
    let holder = match lead.on_click {
        Some(handler) => holder.on_click(handler),
        None => holder,
    };
    let holder = match lead.on_point {
        Some(handler) => holder.on_point(handler),
        None => holder,
    };
    // Larger, the title and what is over it keep to lines no taller together than the mark.
    let large = lead.title_size.is_some();
    div()
        .min_w(0.0)
        .flex()
        .items_center()
        .gap(if large { LEAD_GAP } else { 10.0 })
        .child(holder)
        .child(
            div()
                .min_w(0.0)
                .col()
                .child(
                    div()
                        .flex()
                        .text_size(SMALL_SIZE)
                        .when(large, |line| line.line(HEADLINE_H))
                        .color(OVERLAY2)
                        .child(div().min_w(0.0).truncate().child(text(lead.overline)))
                        .children(lead.after.into_iter().map(|(words, tint)| {
                            div().flex_none().color(tint).child(moving(words).nowrap())
                        })),
                )
                .child(
                    div()
                        .truncate()
                        .weight(SEMIBOLD)
                        .when_some(lead.title_size, |title, size| {
                            title.text_size(size).leading(1.3)
                        })
                        .when_some(lead.title_color, Node::color)
                        .child(moving(lead.title)),
                ),
        )
}

fn close_button() -> Node {
    control(None, CONTROL_RADIUS)
        .size(HEADER_H)
        .color(SUBTEXT1)
        .lit(TEXT)
        .child(text("✕"))
        .on_click(crate::panel::on(|ui| ui.collapse()))
}

fn path_header(path: Vec<SharedString>) -> Node {
    let last = path.len().saturating_sub(1);
    let mut steps = Vec::new();
    for (index, step) in path.into_iter().enumerate() {
        let here = index == last;
        steps.push(
            div()
                .flex_none()
                .nowrap()
                .when(!here, |step| step.color(OVERLAY1))
                .child(moving(step)),
        );
        if !here {
            steps.push(div().flex_none().color(SURFACE1).child(text("›")));
        }
    }
    let leading = div()
        .min_w(0.0)
        .flex()
        .items_center()
        .gap(8.0)
        .text_size(HEADING_SIZE)
        .weight(SEMIBOLD)
        .children(steps);
    header_row(leading, false, None, Vec::new())
}

/// Icon buttons in a strip of their own, each group parted from the next by a line.
fn icon_strip(groups: Vec<Vec<IconButton>>) -> Option<Node> {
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

fn header_row(leading: Node, centred: bool, lead: Option<Node>, buttons: Vec<Button>) -> Node {
    header_row_with(leading, centred, lead, None, buttons, None)
}

fn header_row_with(
    leading: Node,
    centred: bool,
    lead: Option<Node>,
    pick: Option<Node>,
    buttons: Vec<Button>,
    icons: Option<Node>,
) -> Node {
    let end = div()
        .flex()
        .when(centred, |end| end.flex_1().no_shrink().justify_end())
        .when(!centred, Node::flex_none)
        .items_center()
        .gap(6.0)
        .children(pick)
        .children(buttons.into_iter().map(button_node))
        .children(icons)
        .child(close_button());
    div()
        .min_h(HEADER_H)
        .flex_none()
        .flex()
        .items_center()
        .justify_between()
        .gap(16.0)
        .when(centred, |row| {
            row.child(
                div()
                    .flex_1()
                    .min_w(0.0)
                    .flex()
                    .items_center()
                    .children(lead),
            )
        })
        .child(leading)
        .child(end)
}

fn button_node(button: Button) -> Node {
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
            node.tip(button.label.clone())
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
        .tip(button.label)
        .on_click(button.on_click)
}

fn tabs(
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
                Some(path) => node.child(glyph(path, 18.0, tint)).tip(tab.label),
                None => node.child(text(tab.label).nowrap()),
            }
            .on_click(Rc::new(move |ui| select(index, ui)))
        }))
}

fn lead_node(lead: Lead, at: &str) -> Node {
    let (size, fill) = lead.size.map_or((LEAD, 0.8), |size| (size, 1.0));
    let own_hover = matches!(lead.mark, Some(Mark::Drawn(_)));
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

fn trail_node(trail: Trail) -> Node {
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
        Trail::Picks(view) => div().flex_none().child(accordion::picks(view)),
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
            let empty = field.text.is_empty();
            let shown = match (empty, field.focused) {
                (true, true) => format!("{CARET}{}", field.placeholder),
                (true, false) => field.placeholder.to_string(),
                (false, true) => format!("{}{CARET}", field.text),
                (false, false) => field.text.to_string(),
            };
            let caret = if field.focused {
                let at = if empty { 0 } else { field.text.len() };
                at..at + CARET.len()
            } else {
                0..0
            };
            let accent = TextStyle {
                link: true,
                ..TextStyle::default()
            };
            let words = node::styled(shown, vec![(caret, accent)], Vec::new(), None);
            let Some(path) = field.folded else {
                return div()
                    .w(field.width)
                    .min_w(field.width.min(FIELD_MIN_W))
                    .h(STEPPER_H)
                    .px(10.0)
                    .flex()
                    .items_center()
                    .clip()
                    .bg(tinted(SURFACE1, CONTROL_ALPHA), CONTROL_RADIUS)
                    .types(CONTROL_RADIUS)
                    .when(field.focused, |box_| {
                        box_.outline(tinted(ACCENT, 0x8c), CONTROL_RADIUS)
                    })
                    .text_size(SMALL_SIZE)
                    .color(if empty { OVERLAY2 } else { TEXT })
                    .child(words)
                    .when_some(field.on_focus, Node::on_click);
            };
            let open = field.focused || !empty;
            let width = if open { field.width } else { STEPPER_H };
            let glyph_at = if open {
                STEPPER_H - field.width + FIELD_PAD
            } else {
                (STEPPER_H - FIELD_GLYPH) / 2.0
            };
            let fill = if open {
                div()
                    .bg(tinted(SURFACE1, CONTROL_ALPHA), CONTROL_RADIUS)
                    .types(CONTROL_RADIUS)
                    .when(field.focused, |fill| {
                        fill.outline(tinted(ACCENT, 0x8c), CONTROL_RADIUS)
                    })
            } else {
                control(
                    Some(Rest::Fill(tinted(SURFACE1, CONTROL_ALPHA))),
                    CONTROL_RADIUS,
                )
                .tip(field.placeholder)
            };
            div()
                .flex_none()
                .size(STEPPER_H)
                .child(
                    fill.absolute()
                        .top(0.0)
                        .right(0.0)
                        .w(width)
                        .h(STEPPER_H)
                        .eases(Easing::Edge { right: false }, -width, PILL_SPRING)
                        .when_some(field.on_focus, Node::on_click),
                )
                .child(
                    glyph(path, FIELD_GLYPH, SUBTEXT1)
                        .absolute()
                        .top((STEPPER_H - FIELD_GLYPH) / 2.0)
                        .left(glyph_at)
                        .eases(Easing::Shift { x: 1.0, y: 0.0 }, glyph_at, PILL_SPRING),
                )
                .child(
                    div()
                        .absolute()
                        .top(0.0)
                        .right(FIELD_PAD)
                        .w(field.width - 2.0 * FIELD_PAD - FIELD_GLYPH - FIELD_GLYPH_GAP)
                        .h(STEPPER_H)
                        .flex()
                        .items_center()
                        .clip()
                        .text_size(SMALL_SIZE)
                        .color(if empty { OVERLAY2 } else { TEXT })
                        .eases(Easing::Strength, f32::from(u8::from(open)), PILL_SPRING)
                        .child(words),
                )
        }
    }
}

/// The tick box in a row's trail, and its mark.
const TICK_BOX: f32 = 24.0;
const TICK_MARK: f32 = 16.0;
/// Round a quiet button's words, which line up with what is over them.
const REMOVE_PAD: f32 = 10.0;
/// How much closer than a row's end is laid out a quiet button stands to what follows it, as its
/// own padding already keeps them apart.
const QUIET_CLOSER: f32 = 4.0;
const MAIN_PAD: f32 = 12.0;
const STEPPER_H: f32 = 28.0;
/// How narrow a field in a row's trail gets when the row runs out of room.
const FIELD_MIN_W: f32 = 80.0;
/// The glyph a folded field shows, and leads its text with once open.
const FIELD_GLYPH: f32 = 15.0;
const FIELD_GLYPH_GAP: f32 = 6.0;
const FIELD_PAD: f32 = 10.0;
const STEP_W: f32 = 26.0;
const STEP_VALUE_W: f32 = 34.0;
const STEP_RADIUS: f32 = 8.0;

/// Only words until the pointer is on them, which then turn to `lit`.
fn quiet(label: SharedString, lit: u32, on_click: Handler) -> Node {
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

/// How far a view growing out of another has come before what is drawn is near enough where it
/// will end for clicks to reach it, so the panel answers again before it has quite settled.
const SETTLED: f32 = 0.7;

/// Over what a click must not reach while one view passes to the next: a page leaving, or both
/// pages while what is drawn is still far from where it is clicked.
fn settling() -> Node {
    div()
        .absolute()
        .inset(0.0)
        .blocks()
        .on_click(Rc::new(|_| {}))
}

fn frame(view: FrameView, children: Vec<Node>) -> Node {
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
        Look::Raised { urgent } => {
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
            let shape = shape().card(PANEL_RADIUS).when(urgent, |shape| {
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

/// A slider as bars at their levels, lit up to its value, with a line at the value and, while the
/// pointer is over it, a fainter one under the pointer with what it would pick there.
fn bars_slider(value: f32, tint: u32, bars: Bars, on_change: Option<OnChange>) -> Node {
    const BARS_H: f32 = 64.0;
    const BAR_GAP: f32 = 3.0;
    const BAR_MIN: f32 = 4.0;
    const BAR_RADIUS: f32 = 2.0;
    const UNLIT_ALPHA: u8 = 0x29;
    const ALL_ALPHA: u8 = 0x73;
    /// A lit bar fades to this much less of its color at its foot.
    const LIT_FADE: f32 = 0.25;
    const HEAD_W: f32 = 2.0;
    const HEAD_OVER: f32 = 4.0;
    const POINTER_ALPHA: u8 = 0x59;
    const BUBBLE_W: f32 = 44.0;
    const BUBBLE_H: f32 = 18.0;
    const BUBBLE_SIZE: f32 = 12.0;
    const BUBBLE_RISE: f32 = 8.0;
    const BUBBLE_LIFT: f32 = 4.0;
    let count = bars.levels.len().max(1) as f32;
    let unlit = bars.unlit.clamp(0.0, 1.0);
    let row = bars.levels.iter().enumerate().map(|(index, level)| {
        let lit = (index as f32 + 0.5) / count < value;
        let split = if lit {
            color(tint)
        } else {
            tinted(TINT, UNLIT_ALPHA)
        };
        div()
            .flex_1()
            .min_w(0.0)
            .h(BAR_MIN.max(level.clamp(0.0, 1.0) * BARS_H))
            .bg(mixed(split, tinted(tint, ALL_ALPHA), unlit), BAR_RADIUS)
            .when(lit, |bar| bar.fades_down(LIT_FADE * (1.0 - unlit)))
    });
    let reach = BARS_H + 2.0 * HEAD_OVER;
    let line = |share: f32, width: f32, fill: [f32; 4], shown: f32| {
        div()
            .absolute()
            .top(-HEAD_OVER + reach * (1.0 - shown))
            .h(reach * shown)
            .left_share(share)
            .ml(-width / 2.0)
            .w(width)
            .bg(fill, PILL)
    };
    let head = (unlit < 1.0).then(|| line(value, HEAD_W, color(TEXT), 1.0 - unlit));
    let pointer = bars.pointer.map(|(share, words, shown)| {
        let share = share.clamp(0.0, 1.0);
        let shown = shown.clamp(0.0, 1.0) * (1.0 - unlit);
        let bubble = div()
            .absolute()
            .opacity(shown)
            .top(-(HEAD_OVER + BUBBLE_RISE + BUBBLE_H) + BUBBLE_LIFT * (1.0 - shown))
            .left_share(share)
            .ml(-BUBBLE_W / 2.0)
            .w(BUBBLE_W)
            .h(BUBBLE_H)
            .flex()
            .items_center()
            .justify_center()
            .bg(color(TEXT), BADGE_RADIUS)
            .text_size(BUBBLE_SIZE)
            .weight(MEDIUM)
            .color(CRUST)
            .child(text(words).nowrap());
        [
            line(share, 1.0, tinted(TEXT, POINTER_ALPHA), 1.0).opacity(shown),
            bubble,
        ]
    });
    let node = div()
        .w_full()
        .h(BARS_H)
        .flex()
        .items_end()
        .gap(BAR_GAP)
        .children(row)
        .children(pointer.into_iter().flatten())
        .children(head);
    let node = match bars.on_point {
        Some(handler) => node.on_point(handler),
        None => node,
    };
    match on_change {
        Some(on_change) => node.slides(on_change),
        None => node,
    }
}

fn slider(view: Slider) -> Node {
    if let Some(bars) = view.bars {
        return bars_slider(view.value.clamp(0.0, 1.0), view.color, bars, view.on_change);
    }
    let value = view.value.clamp(0.0, 1.0);
    let (height, radius) = match view.label {
        Some(_) => (LARGE_H, CONTROL_RADIUS),
        None if view.thin => (slider_fill::THIN_H, PILL),
        None => (TRACK_H, PILL),
    };
    let fill_tint = if view.signal.is_some() {
        tinted(view.color, DIM_ALPHA)
    } else {
        color(view.color)
    };
    let label_row = |inside: &SliderLabel, tint: u32| {
        div()
            .absolute()
            .top(0.0)
            .left(0.0)
            .right(0.0)
            .h(height)
            .flex()
            .items_center()
            .gap(10.0)
            .px(LARGE_PAD)
            .text_size(SMALL_SIZE)
            .weight(SEMIBOLD)
            .color(tint)
            .nowrap()
            .children(
                inside
                    .glyph
                    .clone()
                    .map(|path| glyph(path, LARGE_GLYPH, tint)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(0.0)
                    .truncate()
                    .child(moving(inside.label.clone())),
            )
            .child(div().flex_none().child(moving(inside.amount.clone())))
    };
    let light = view.label.as_ref().map(|inside| label_row(inside, TEXT));
    let dark = view
        .label
        .as_ref()
        .filter(|_| value > 0.0)
        .map(|inside| label_row(inside, ON_ACCENT).w_share(1.0 / value));
    let signal = view
        .signal
        .map(|signal| signal.clamp(0.0, 1.0))
        .filter(|signal| *signal > 0.0)
        .map(|signal| {
            div()
                .absolute()
                .top(0.0)
                .left(0.0)
                .h_full()
                .w_share(signal * value)
                .bg(color(view.color), radius)
        });
    let track = div()
        .w_full()
        .h(height)
        .bg(tinted(TINT, TRACK_ALPHA), radius)
        .children(light)
        .child(
            div()
                .absolute()
                .top(0.0)
                .left(0.0)
                .h_full()
                .springy_with(value, slider_fill::FILL_SPRING)
                .clip()
                .bg(fill_tint, radius)
                .children(dark),
        )
        .children(signal);
    let node = div()
        .w_full()
        .when(view.label.is_none() && !view.thin, |hit| {
            hit.py((HIT_H - TRACK_H) / 2.0)
        })
        .child(track);
    match view.on_change {
        Some(on_change) => node.slides(on_change),
        None => node,
    }
}

fn segments_row(level: f32, hold: f32) -> Node {
    const COUNT: usize = 32;
    let half = 0.5 / COUNT as f32;
    div()
        .flex()
        .gap(2.0)
        .h(4.0)
        .children((0..COUNT).map(|index| {
            let at = (index as f32 + 0.5) / COUNT as f32;
            let lit = at <= level || (hold > level && (at - hold).abs() < half);
            let fill = if lit {
                color(segments::color(at))
            } else {
                tinted(TINT, TRACK_ALPHA)
            };
            div().flex_1().h_full().bg(fill, 1.0)
        }))
}

pub(super) fn text_block(content: &Text) -> Node {
    let node = match content.tone {
        Tone::Heading => div()
            .text_size(SMALL_SIZE)
            .weight(SEMIBOLD)
            .color(SUBTEXT1)
            .child(text(content.text.clone())),
        Tone::Caption(tint) => div()
            .text_size(CAPTION)
            .weight(SEMIBOLD)
            .color(tint)
            .child(moving(content.text.clone())),
        Tone::Note => div()
            .w_full()
            .py(NOTE_PAD)
            .when(content.min_width.is_some(), |note| {
                note.pb(NOTE_PAD + HELD_NOTE_LINE)
            })
            .flex()
            .justify_center()
            .text_size(SMALL_SIZE)
            .color(SUBTEXT1)
            .child(moving(content.text.clone())),
        Tone::Body | Tone::Reading => {
            let reading = matches!(content.tone, Tone::Reading);
            let (size, line) = if reading {
                (TEXT_SIZE, 22.0)
            } else {
                (BODY_SIZE, BODY_LINE)
            };
            let words = if content.spans.is_empty() && content.links.is_empty() {
                match content.lines {
                    Some(most) => node::clamped(content.text.clone(), most),
                    None => text(content.text.clone()),
                }
            } else {
                node::styled(
                    content.text.clone(),
                    content.spans.clone(),
                    content.links.clone(),
                    content.lines,
                )
            };
            div()
                .line(line)
                .text_size(size)
                .when(reading, |prose| prose.weight(400))
                .when_some(content.lines, |body, most| {
                    body.max_h(line * most as f32).clip()
                })
                .child(words)
        }
    };
    node.when_some(content.min_width, Node::min_w)
        .when_some(content.max_width, |node, width| {
            node.max_w(width).truncate()
        })
}

fn calendar(view: CalendarView) -> Node {
    const DAY_H: f32 = 40.0;
    const TODAY: f32 = 36.0;
    const DAY_GAP: f32 = 4.0;
    const DOT: f32 = 5.0;
    const DOT_GAP: f32 = 3.0;
    /// From the day's square's bottom to its dots.
    const DOTS_Y: f32 = 5.0;
    /// How far a day's number moves up to make room for its dots.
    const NUMBER_LIFT: f32 = 6.0;
    const MORE_SIZE: f32 = 9.0;
    /// How much of its color a day of another month keeps.
    const OUTSIDE_TINT: f32 = 0.6;
    const NAMES: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    /// Six weeks of days.
    const GRID_H: f32 = 6.0 * DAY_H + 5.0 * DAY_GAP;
    let offset = view.offset;
    let today = Local::now().date_naive();
    let first_of_today = NaiveDate::from_ymd_opt(today.year(), today.month(), 1).unwrap_or(today);
    let first_of = |offset: i32| {
        if offset >= 0 {
            first_of_today.checked_add_months(Months::new(offset.unsigned_abs()))
        } else {
            first_of_today.checked_sub_months(Months::new(offset.unsigned_abs()))
        }
        .unwrap_or(first_of_today)
    };
    let week_start = view.week_start.num_days_from_monday();
    let marks: HashMap<NaiveDate, (&[u32], f32)> = view
        .marks
        .iter()
        .map(|marks| (marks.day, (marks.colors.as_slice(), marks.grow)))
        .collect();
    let tints: HashMap<NaiveDate, u32> = view.tints.iter().copied().collect();
    let picked = view.picked.filter(|day| *day != today);
    let selection = view.selection;
    let on_pick = view.on_pick.clone();
    let nav = |word: &'static str, handler: Handler| {
        control(None, CONTROL_RADIUS)
            .size(HEADER_H)
            .text_size(HEADING_SIZE)
            .child(text(word))
            .on_click(handler)
    };
    let back = (offset != 0 || picked.is_some()).then(|| {
        control(None, CONTROL_RADIUS)
            .h(HEADER_H)
            .px(12.0)
            .text_size(SMALL_SIZE)
            .weight(SEMIBOLD)
            .color(ACCENT)
            .child(text("Today"))
            .on_click(view.on_today.clone())
    });
    let weekdays = div().flex().children((0..7).map(|index| {
        let day = (week_start as usize + index) % 7;
        div()
            .flex_1()
            .flex()
            .justify_center()
            .text_size(SMALL_SIZE)
            .weight(SEMIBOLD)
            .color(if day >= 5 { PEACH } else { TEXT })
            .child(text(NAMES[day]))
    }));
    let grid = |month: i32| {
        let first = first_of(month);
        let back_days = (7 + first.weekday().num_days_from_monday() - week_start) % 7;
        let start = first - Duration::days(back_days.into());
        let weeks = (0..6).map(|week| {
            div().flex().gap(DAY_GAP).children((0..7).map(|weekday| {
                let date = start + Duration::days(week * 7 + weekday);
                let in_month = date.month() == first.month();
                let is_today = date == today;
                let is_picked = selection.is_none() && picked == Some(date);
                let (colors, grow) = marks.get(&date).copied().unwrap_or_default();
                let dot = DOT * grow.clamp(0.0, 1.0);
                let dots = (!colors.is_empty()).then(|| {
                    div()
                        .absolute()
                        .left(0.0)
                        .right(0.0)
                        .bottom(DOTS_Y)
                        .h(DOT)
                        .flex()
                        .items_center()
                        .justify_center()
                        .gap(DOT_GAP)
                        .children(colors.iter().take(MOST_DOTS).map(|tint| {
                            div()
                                .size(dot)
                                .flex_none()
                                .bg(color(if is_today { ON_ACCENT } else { *tint }), dot / 2.0)
                        }))
                        .when(colors.len() > MOST_DOTS, |row| {
                            row.child(
                                div()
                                    .h(DOT)
                                    .flex()
                                    .items_center()
                                    .text_size(MORE_SIZE)
                                    .weight(BOLD)
                                    .color(if is_today { ON_ACCENT } else { OVERLAY2 })
                                    .child(text("+")),
                            )
                        })
                });
                let number = div()
                    .when(dots.is_some(), |number| number.pb(NUMBER_LIFT))
                    .when_some(tints.get(&date).filter(|_| !is_today), |number, tint| {
                        number
                            .color(*tint)
                            .opacity(if in_month { 1.0 } else { OUTSIDE_TINT })
                    })
                    .child(text(date.day().to_string()));
                let square = match &on_pick {
                    Some(pick) => {
                        let pick = pick.clone();
                        let handler: Handler = Rc::new(move |ui| pick(date, ui));
                        control(None, CONTROL_RADIUS).on_click(handler)
                    }
                    None => div().flex().items_center().justify_center(),
                }
                .size(TODAY)
                .when(is_today, |cell| {
                    cell.bg(color(ACCENT), CONTROL_RADIUS).weight(BOLD)
                })
                .when(is_picked, |cell| {
                    cell.bg(tinted(TINT, SELECTED_ALPHA), CONTROL_RADIUS)
                })
                .child(number)
                .children(dots);
                div()
                    .flex_1()
                    .min_w(DAY_H)
                    .h(DAY_H)
                    .flex()
                    .items_center()
                    .justify_center()
                    .color(match (is_today, in_month) {
                        (true, _) => ON_ACCENT,
                        (false, true) => TEXT,
                        (false, false) => OVERLAY2,
                    })
                    .child(square)
            }))
        });
        // Behind the days, so it glides under them from one to the next.
        let square = selection.filter(|_| month == offset).map(|at| {
            let column = at.column.clamp(0.0, 6.0);
            div()
                .absolute()
                .left_share(column / 7.0 + 1.0 / 14.0)
                .ml(column * DAY_GAP / 7.0 - 3.0 * DAY_GAP / 7.0 - TODAY / 2.0)
                .top(at.row.clamp(0.0, 5.0) * (DAY_H + DAY_GAP) + (DAY_H - TODAY) / 2.0)
                .size(TODAY)
                .opacity(at.opacity.clamp(0.0, 1.0))
                .bg(tinted(TINT, SELECTED_ALPHA), CONTROL_RADIUS)
        });
        div().col().gap(DAY_GAP).children(square).children(weeks)
    };
    // The month settled on, or the two either side of where the slide has got to.
    let position = view.position;
    let below = position.floor() as i32;
    let mut shown: Vec<(i32, f32)> = [below, below + 1]
        .into_iter()
        .map(|month| (month, month as f32 - position))
        .filter(|(_, shift)| shift.abs() < 0.999)
        .collect();
    if shown.is_empty() {
        shown.push((offset, 0.0));
    }
    let titles = div()
        .flex_1()
        .h(HEADER_H)
        .clip()
        .children(shown.iter().map(|(month, shift)| {
            div()
                .absolute()
                .left(8.0)
                .top(shift * HEADER_H)
                .h(HEADER_H)
                .flex()
                .items_center()
                .opacity(1.0 - shift.abs())
                .text_size(HEADING_SIZE)
                .weight(SEMIBOLD)
                .nowrap()
                .child(text(first_of(*month).format("%B %Y").to_string()))
        }));
    let grids = div()
        .h(GRID_H)
        .clip()
        .children(shown.iter().map(|(month, shift)| {
            grid(*month)
                .absolute()
                .top(0.0)
                .left_share(*shift)
                .w_full()
                .opacity(1.0 - shift.abs())
        }));
    div()
        .col()
        .gap(DAY_GAP)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .pb(6.0)
                .child(titles)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(2.0)
                        .children(back)
                        .child(nav("‹", view.on_previous.clone()))
                        .child(nav("›", view.on_next.clone())),
                ),
        )
        .child(div().pb(4.0).child(weekdays))
        .child(grids)
}

fn meter(view: Meter) -> Node {
    match view.shape {
        Shape::Bar => bar_meter(view),
        Shape::Ring => ring_meter(view),
        Shape::History { .. } => history_meter(view),
    }
}

fn meters_row(columns: usize, meters: Vec<Meter>) -> Node {
    if meters
        .iter()
        .all(|meter| matches!(meter.shape, Shape::Ring))
    {
        return div()
            .wrap()
            .gap_y(10.0)
            .children(meters.into_iter().map(ring_meter));
    }
    let columns = columns.max(1);
    let mut cells = meters.into_iter().peekable();
    let mut rows = Vec::new();
    while cells.peek().is_some() {
        let row: Vec<Node> = (0..columns)
            .map(|_| match cells.next() {
                Some(next) => div().flex_1().min_w(0.0).child(meter(next)),
                None => div().flex_1(),
            })
            .collect();
        rows.push(div().flex().gap(18.0).children(row));
    }
    div().col().gap(12.0).children(rows)
}

fn bar_meter(view: Meter) -> Node {
    const WIDTH: f32 = 360.0;
    const GLYPH: f32 = 22.0;
    const TILE: f32 = 40.0;
    let muted = view.level.is_some_and(|(_, muted)| muted);
    let tint = if muted { OVERLAY2 } else { view.color };
    let tile = view.glyph.clone().map(|path| {
        div()
            .size(TILE)
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .bg(tinted(tint, ACCENT_TINT_ALPHA), CONTROL_RADIUS)
            .child(glyph(path, GLYPH, tint))
    });
    let row = match tile {
        Some(tile) => div().w(WIDTH).px(4.0).child(tile),
        None => div().w_full(),
    }
    .flex()
    .items_center()
    .gap(12.0);
    let Some((value, muted)) = view.level else {
        return row.child(
            div()
                .flex_1()
                .min_w(0.0)
                .col()
                .gap(2.0)
                .when(!view.caption.is_empty(), |words| {
                    words.child(
                        div()
                            .text_size(SMALL_SIZE)
                            .color(SUBTEXT1)
                            .child(moving(view.caption.clone())),
                    )
                })
                .child(
                    div()
                        .min_w(0.0)
                        .truncate()
                        .weight(SEMIBOLD)
                        .color(view.color)
                        .child(moving(view.label.clone())),
                ),
        );
    };
    let percent = (value * 100.0).round() as i32;
    let heading = div()
        .flex()
        .items_baseline()
        .gap(8.0)
        .min_w(0.0)
        .when(!view.caption.is_empty(), |line| {
            line.child(
                div()
                    .flex_none()
                    .text_size(SMALL_SIZE)
                    .color(SUBTEXT1)
                    .child(moving(view.caption.clone()).nowrap()),
            )
        })
        .child(
            div()
                .min_w(0.0)
                .truncate()
                .weight(SEMIBOLD)
                .child(moving(view.label.clone())),
        );
    let amount = div()
        .flex_none()
        .weight(SEMIBOLD)
        .color(if muted { OVERLAY2 } else { TEXT })
        .child(
            moving(if muted {
                "Muted".to_owned()
            } else {
                format!("{percent}%")
            })
            .nowrap(),
        );
    row.child(
        div()
            .flex_1()
            .min_w(0.0)
            .col()
            .gap(2.0)
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .justify_between()
                    .gap(12.0)
                    .child(heading)
                    .child(amount),
            )
            .child(slider(Slider {
                thin: false,
                bars: None,
                value: if muted { 0.0 } else { value },
                color: tint,
                signal: None,
                on_change: None,
                label: None,
            })),
    )
}

fn ring_meter(view: Meter) -> Node {
    const RING: f32 = 54.0;
    const RING_GLYPH: f32 = 22.0;
    const RING_W: f32 = 84.0;
    let level = view.level.map_or(0.0, |(level, _)| level.clamp(0.0, 1.0));
    let dial = ring(RING, level, view.color)
        .flex()
        .items_center()
        .justify_center()
        .children(
            view.glyph
                .clone()
                .map(|path| glyph(path, RING_GLYPH, SUBTEXT1)),
        );
    div()
        .w(RING_W)
        .col()
        .items_center()
        .gap(4.0)
        .child(dial)
        .child(
            div()
                .pt(2.0)
                .text_size(13.0)
                .weight(SEMIBOLD)
                .child(moving(format!("{}%", (level * 100.0).round() as i32))),
        )
        .child(
            div()
                .max_w(RING_W)
                .truncate()
                .text_size(11.0)
                .color(OVERLAY2)
                .child(moving(view.label)),
        )
}

fn history_meter(view: Meter) -> Node {
    const NAME: f32 = 11.5;
    const GLYPH: f32 = 14.0;
    const VALUE: f32 = 20.0;
    const UNIT: f32 = 12.0;
    const HEIGHT: f32 = 24.0;
    let Shape::History {
        amount,
        unit,
        history,
        phase,
    } = view.shape
    else {
        return div();
    };
    let history = history.map(|series| {
        div()
            .h(HEIGHT)
            .mt(4.0)
            .child(node::chart(vec![series], phase).size_full())
    });
    let spaced = !unit.starts_with(['%', '°']);
    div()
        .col()
        .child(
            div()
                .flex()
                .items_center()
                .gap(5.0)
                .text_size(NAME)
                .weight(SEMIBOLD)
                .color(view.color)
                .children(view.glyph.map(|path| glyph(path, GLYPH, view.color)))
                .child(div().min_w(0.0).truncate().child(moving(view.label))),
        )
        .child(
            div()
                .flex()
                .items_baseline()
                .when(spaced, |figure| figure.gap(3.0))
                .leading(1.2)
                .child(
                    div()
                        .text_size(VALUE)
                        .weight(SEMIBOLD)
                        .child(moving(amount).nowrap()),
                )
                .child(
                    div()
                        .text_size(UNIT)
                        .color(SUBTEXT1)
                        .eases(Easing::Beside, 0.0, FILL_SPRING)
                        .child(moving(unit).nowrap()),
                ),
        )
        .children(history)
}

/// The cover, or its glyph on its tint.
fn cover(cover: Cover, tint: u32, side: f32, radius: f32, glyph_side: f32) -> Node {
    let tile = div()
        .size(side)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .clip();
    match cover.art {
        Some(path) => tile.child(
            node::picture(crate::picture::Picture::File(path), side)
                .cover()
                .rounded(radius),
        ),
        None => tile
            .bg(tinted(tint, ACCENT_TINT_ALPHA), radius)
            .children(cover.glyph.map(|path| glyph(path, glyph_side, tint))),
    }
}

/// A round transport button: raised glass, filled with `fill` instead, or dim without an action.
fn round(
    path: Option<PathBuf>,
    size: f32,
    fill: Option<u32>,
    tint: u32,
    action: Option<Handler>,
) -> Node {
    const GLYPH_SHARE: f32 = 0.42;
    let mark = path.map(|path| glyph(path, (size * GLYPH_SHARE).round(), tint));
    match action {
        Some(action) => control(
            Some(fill.map_or(Rest::Raised, |fill| Rest::Fill(color(fill)))),
            PILL,
        )
        .size(size)
        .flex_none()
        .children(mark)
        .on_click(action),
        None => div()
            .size(size)
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .bg(tinted(TINT, PLAYER_OFF_ALPHA), PILL)
            .children(mark.map(|mark| mark.opacity(PLAYER_OFF_OPACITY))),
    }
}

/// `side` across, shrinking with it; its tint easing in as it turns on, and its corner mark
/// growing out of the glyph's corner.
fn toggle(toggle: Toggle, tint: u32, side: f32) -> Node {
    const CORNER_SIZE: f32 = 9.0;
    let share = (side / TOGGLE).clamp(0.0, 1.0);
    let on = toggle.on.clamp(0.0, 1.0);
    let mark = crate::theme::mix(TEXT, tint, on);
    let alpha = (f32::from(PLAYER_ON_ALPHA) * on).round() as u8;
    let corner = toggle
        .corner
        .filter(|(_, grown)| *grown > 0.01)
        .map(|(words, grown)| {
            div()
                .absolute()
                .right(6.0 * share)
                .bottom(4.0 * share)
                .text_size(CORNER_SIZE * grown * share)
                .weight(BOLD)
                .color(tint)
                .opacity(grown)
                .child(text(words).nowrap())
        });
    control(Some(Rest::Raised), PILL)
        .size(side)
        .flex_none()
        .child(div().absolute().inset(0.0).bg(tinted(tint, alpha), PILL))
        .children(toggle.glyph.map(|path| glyph(path, 16.0 * share, mark)))
        .children(corner)
        .tip(toggle.label)
        .on_click(toggle.on_click)
}

/// The play button's mark: two bars at `paused` 0, folding into a triangle at 1.
fn play_glyph(paused: f32, side: f32, tint: u32) -> Node {
    use crate::drawing::{Drawing, Shape};
    let paused = paused.clamp(0.0, 1.0);
    let scale = side / 24.0;
    let fold = |bars: [(f32, f32); 4], triangle: [(f32, f32); 4]| {
        bars.iter()
            .zip(triangle)
            .map(|(&(ax, ay), (bx, by))| {
                (
                    (ax + (bx - ax) * paused) * scale,
                    (ay + (by - ay) * paused) * scale,
                )
            })
            .collect::<Vec<_>>()
    };
    let fill = color(tint);
    let halves = [
        fold(
            [(6.0, 4.0), (10.0, 4.0), (10.0, 20.0), (6.0, 20.0)],
            [(7.0, 4.0), (12.5, 7.6), (12.5, 16.4), (7.0, 20.0)],
        ),
        fold(
            [(14.0, 4.0), (18.0, 4.0), (18.0, 20.0), (14.0, 20.0)],
            [(12.5, 7.6), (20.0, 12.0), (20.0, 12.0), (12.5, 16.4)],
        ),
    ];
    node::drawing(
        "player-play",
        Drawing {
            side,
            shapes: halves
                .into_iter()
                .map(|points| Shape::Fill {
                    points,
                    color: fill,
                })
                .collect(),
        },
    )
}

fn stopped_row(row: Stopped) -> Node {
    const COVER: f32 = 48.0;
    const COVER_RADIUS: f32 = 10.0;
    const ROW_PAD: f32 = 8.0;
    const ROW_GAP: f32 = 12.0;
    const ROW_CORNER: f32 = 12.0;
    div()
        .flex()
        .items_center()
        .gap(ROW_GAP)
        .p(ROW_PAD)
        .card(ROW_CORNER)
        .named(&row.id)
        .child(cover(row.cover, row.tint, COVER, COVER_RADIUS, 22.0))
        .child(
            div()
                .flex_1()
                .min_w(0.0)
                .col()
                .child(
                    div()
                        .text_size(TEXT_SIZE)
                        .weight(MEDIUM)
                        .truncate()
                        .child(text(row.title)),
                )
                .child(
                    div()
                        .text_size(SMALL_SIZE)
                        .color(SUBTEXT1)
                        .truncate()
                        .child(text(row.detail)),
                ),
        )
        .child(round(row.play, 36.0, None, TEXT, Some(row.on_play)))
}

/// A shuffle or repeat button's side.
const TOGGLE: f32 = 34.0;
const PLAYER_OFF_ALPHA: u8 = 0x0d;
const PLAYER_OFF_OPACITY: f32 = 0.45;
const PLAYER_ON_ALPHA: u8 = 0x29;

/// How far a step has come, as a thin bar along its card's foot.
fn route_bar(progress: RouteProgress, state: StopState, tint: u32) -> Node {
    const BAR_H: f32 = 5.0;
    const NOTCH_GAP: f32 = 3.0;
    /// The share of the bar a step with no way to say how far lights.
    const UNKNOWN_SHARE: f32 = 0.3;
    let track = tinted(SURFACE1, TRACK_ALPHA);
    let part = |share: f32, fill: [f32; 4]| {
        div()
            .absolute()
            .left(0.0)
            .top(0.0)
            .h_full()
            .springy(share.clamp(0.0, 1.0))
            .bg(fill, BAR_H / 2.0)
    };
    let bar = div()
        .w_full()
        .h(BAR_H)
        .flex_none()
        .bg(track, BAR_H / 2.0)
        .clip();
    match (state, progress) {
        (StopState::Reached, _) => bar.child(part(1.0, tinted(GREEN, DONE_BAR_ALPHA))),
        (StopState::NotYet | StopState::Skipped, _) | (_, RouteProgress::Empty) => bar,
        (_, RouteProgress::Share { done, running }) => bar
            .child(part(done + running, tinted(tint, RUNNING_BAR_ALPHA)))
            .child(part(done, tinted(tint, 0xff))),
        (_, RouteProgress::Unknown) => bar.child(
            node::pulse(
                PulseKind::Slide(UNKNOWN_SHARE),
                tinted(tint, 0xff),
                BAR_H / 2.0,
            )
            .absolute()
            .inset(0.0),
        ),
        (_, RouteProgress::Notches { done, total }) => div()
            .w_full()
            .h(BAR_H)
            .flex_none()
            .flex()
            .gap(NOTCH_GAP)
            .children((0..total).map(|notch| {
                let fill = if notch < done {
                    tinted(tint, 0xff)
                } else if notch == done && state == StopState::Failed {
                    tinted(CRITICAL, 0xff)
                } else if notch == done {
                    tinted(tint, RUNNING_BAR_ALPHA)
                } else {
                    track
                };
                div().flex_1().h_full().bg(fill, BAR_H / 2.0)
            })),
    }
}

/// One step's card: its badge, name, warnings and time, what it is doing, and its bar.
fn route_card(number: usize, stop: Stop) -> Node {
    const BADGE: f32 = 22.0;
    const BADGE_SIZE: f32 = 11.0;
    const PAD_X: f32 = 14.0;
    const PAD_TOP: f32 = 11.0;
    const PAD_BOTTOM: f32 = 12.0;
    const LINE_GAP: f32 = 6.0;
    const NAME_GAP: f32 = 9.0;
    const WARN_H: f32 = 16.0;
    /// How far the step under way rises over the others.
    const LIFT: f32 = 2.0;
    const RUNNING_GROW: f32 = 1.5;
    let Stop {
        label,
        state,
        time,
        left,
        detail,
        progress,
        warnings,
        tip,
        on_click,
        selected,
    } = stop;
    let (tint, words, figure) = match state {
        StopState::Reached => (GREEN, GREEN, GREEN),
        StopState::Pending => (ACCENT, TEXT, TEXT),
        StopState::Failed => (CRITICAL, CRITICAL, CRITICAL),
        StopState::NotYet | StopState::Skipped => (OVERLAY0, OVERLAY2, OVERLAY0),
    };
    let quiet = matches!(state, StopState::NotYet | StopState::Skipped);
    let pending = state == StopState::Pending;
    let badge = div()
        .size(BADGE)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .text_size(BADGE_SIZE)
        .weight(BOLD);
    let badge = match state {
        StopState::Reached | StopState::Failed => badge
            .bg(tinted(tint, 0xff), BADGE_RADIUS)
            .color(CRUST)
            .child(text(if state == StopState::Reached {
                "✓"
            } else {
                "✕"
            })),
        StopState::Pending => badge
            .bg(tinted(ACCENT, ACCENT_TINT_ALPHA), BADGE_RADIUS)
            .child(node::pulse(PulseKind::Glow, color(ACCENT), STATUS_DOT / 2.0).size(STATUS_DOT)),
        StopState::NotYet | StopState::Skipped => badge
            .outline(tinted(OVERLAY0, CARD_BORDER_ALPHA), BADGE_RADIUS)
            .color(OVERLAY0)
            .child(text(number.to_string())),
    };
    let warning = warnings.map(|(count, on_click)| {
        div()
            .flex_none()
            .h(WARN_H)
            .px(5.0)
            .flex()
            .items_center()
            .bg(tinted(YELLOW, CHOSEN_ALPHA), BADGE_RADIUS)
            .text_size(BADGE_SIZE)
            .weight(SEMIBOLD)
            .color(YELLOW)
            .child(text(format!("⚠ {count}")))
            .when_some(on_click, |chip, handler| {
                chip.hover(BADGE_RADIUS).on_click(handler)
            })
    });
    let line = if left.is_empty() {
        detail
    } else {
        format!("{left} · {detail}").into()
    };
    let fill = if quiet {
        tinted(SURFACE1, CARD_ALPHA)
    } else {
        tinted(SURFACE1, NOTIFICATION_ALPHA)
    };
    let detail_color = if pending { SUBTEXT1 } else { OVERLAY2 };
    let border = if selected {
        tinted(ACCENT, 0xff)
    } else if quiet {
        tinted(SURFACE1, NOTIFICATION_ALPHA)
    } else {
        tinted(SURFACE1, CARD_BORDER_ALPHA)
    };
    div()
        .flex_1()
        .grow(if pending { RUNNING_GROW } else { 1.0 })
        .min_w(0.0)
        .h(ROUTE_H)
        .col()
        .gap(LINE_GAP)
        .px(PAD_X)
        .pt(PAD_TOP)
        .pb(PAD_BOTTOM)
        .when(pending, |card| {
            card.mt(-LIFT).beams_round(true, PANEL_RADIUS)
        })
        .when(!quiet, |card| card.casts(PANEL_RADIUS))
        .bg(fill, PANEL_RADIUS)
        .when(!quiet, |card| {
            card.wash(tinted(tint, STEP_WASH_ALPHA), PANEL_RADIUS)
        })
        .outline(border, PANEL_RADIUS)
        .when_some(tip, Node::tip)
        .when_some(on_click, |card, handler| {
            card.hover(PANEL_RADIUS).on_click(handler)
        })
        .child(
            div()
                .flex()
                .items_center()
                .gap(NAME_GAP)
                .child(badge)
                .child(
                    div()
                        .flex_none()
                        .text_size(SMALL_SIZE)
                        .weight(SEMIBOLD)
                        .color(words)
                        .child(text(label)),
                )
                .children(warning)
                .child(
                    div()
                        .ml_auto()
                        .flex_none()
                        .line(BADGE)
                        .text_size(FIGURE_SIZE)
                        .weight(SEMIBOLD)
                        .color(figure)
                        .child(moving(time)),
                ),
        )
        .child(
            div()
                .min_w(0.0)
                .text_size(CAPTION)
                .color(detail_color)
                .truncate()
                .child(moving(line)),
        )
        .child(route_bar(progress, state, tint))
}

/// Steps as raised cards across, joined by chevrons that turn green past a reached step.
fn route(stops: Vec<Stop>) -> Node {
    const CHEVRON_W: f32 = 18.0;
    let mut row = div().w_full().flex().items_center();
    let mut reached = false;
    for (index, stop) in stops.into_iter().enumerate() {
        if index > 0 {
            row = row.child(
                div()
                    .w(CHEVRON_W)
                    .flex_none()
                    .flex()
                    .justify_center()
                    .text_size(TITLE_SIZE)
                    .color(if reached { GREEN } else { OVERLAY0 })
                    .child(text("›")),
            );
        }
        reached = stop.state == StopState::Reached;
        row = row.child(route_card(index + 1, stop));
    }
    row
}

fn empty(view: EmptyView) -> Node {
    const GLYPH: f32 = 30.0;
    /// A tinted glyph's tile, as big as a tool's header lead.
    const MARK: f32 = 36.0;
    /// Wider words wrap.
    const TEXT_W: f32 = 300.0;
    let action = view.action.map(|action| {
        buttons(ButtonRow {
            lead: None,
            buttons: vec![IconButton {
                glyph: action.glyph,
                color: Some(ACCENT),
                label: action.label,
                active: true,
                badge: None,
                enabled: true,
                busy: false,
                on_click: action.on_click,
            }],
            compact: false,
            indent: 0.0,
            menu: None,
            end: false,
            fill: false,
            labels: true,
        })
        .mt(8.0)
    });
    div()
        .w_full()
        .when_some(view.height, |space, height| space.h(height))
        .col()
        .items_center()
        .justify_center()
        .gap(6.0)
        .children(view.glyph.map(|path| {
            match view.tint {
                Some(tint) => div()
                    .mb(4.0)
                    .size(MARK)
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(tinted(tint, ACCENT_TINT_ALPHA), CONTROL_RADIUS)
                    .child(mark(&Mark::Glyph(path, tint), MARK, 0.55, "empty")),
                None => div().mb(4.0).child(glyph(path, GLYPH, OVERLAY1)),
            }
        }))
        .child(
            div()
                .text_size(TEXT_SIZE)
                .weight(SEMIBOLD)
                .color(TEXT)
                .child(text(view.title)),
        )
        .when(!view.text.is_empty(), |space| {
            space.child(
                div()
                    .max_w(TEXT_W)
                    .col()
                    .items_center()
                    .text_size(SMALL_SIZE)
                    .color(OVERLAY1)
                    .centred_lines()
                    .child(text(view.text)),
            )
        })
        .children(action)
}

fn buttons(row: ButtonRow) -> Node {
    let labels = row.labels;
    buttons_shown(row, labels)
}

/// With `labels`, each button shows its label beside its glyph rather than as its tooltip.
fn buttons_shown(mut row: ButtonRow, labels: bool) -> Node {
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
                .when(!labelled, |node| node.tip(button.label.clone()))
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

/// With room kept past its corner, so a badge coming and going moves nothing.
fn badged(target: Node, badge: Option<SharedString>) -> Node {
    const OVERHANG: f32 = crate::components::button::BADGE_OVERHANG;
    const SIDE: f32 = 17.0;
    const RING: f32 = 2.0;
    div()
        .flex_none()
        .pt(OVERHANG)
        .pr(OVERHANG)
        .child(target)
        .when_some(badge, |holder, words| {
            holder.child(
                div()
                    .absolute()
                    .top(0.0)
                    .right(0.0)
                    .flex()
                    .min_w(SIDE)
                    .h(SIDE)
                    .p(RING)
                    .bg(color(crate::theme::BASE), BADGE_RADIUS)
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .items_center()
                            .justify_center()
                            .px(4.0)
                            .text_size(10.5)
                            .weight(BOLD)
                            .color(ON_ACCENT)
                            .bg(color(ACCENT), BADGE_RADIUS - RING)
                            .child(moving(words)),
                    ),
            )
        })
}

fn action(tile: ActionTile) -> Node {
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

fn pick(tile: ActionTile) -> Node {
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

/// One line of a warning, however many it was given; the rest shows in its tooltip.
fn warning(warning: Warning) -> Node {
    let tint = warning.color;
    let full = format!("{} {}", warning.label, warning.value);
    let value: SharedString = warning
        .value
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default()
        .into();
    let chip = div()
        .flex()
        .items_center()
        .min_w(0.0)
        .max_w_share(1.0)
        .h(30.0)
        .pl(6.0)
        .pr(12.0)
        .gap(7.0)
        .text_size(12.0)
        .weight(SEMIBOLD)
        .bg(tinted(tint, ACCENT_TINT_ALPHA / 2), CONTROL_RADIUS)
        .child(
            div()
                .size(20.0)
                .flex()
                .items_center()
                .justify_center()
                .bg(color(tint), BADGE_RADIUS)
                .children(warning.glyph.map(|path| glyph(path, 14.0, ON_ACCENT))),
        )
        .child(div().flex_none().child(moving(warning.label).nowrap()))
        .child(
            div()
                .min_w(0.0)
                .truncate()
                .color(tint)
                .child(moving(value).nowrap()),
        )
        .tip(full);
    match warning.on_click {
        Some(handler) => chip.hover(CONTROL_RADIUS).on_click(handler),
        None => chip,
    }
}

fn facts(items: Vec<(SharedString, SharedString, Option<u32>)>) -> Node {
    let mut rows = Vec::new();
    let mut items = items.into_iter().peekable();
    while items.peek().is_some() {
        let row: Vec<_> = items.by_ref().take(3).collect();
        rows.push(
            div()
                .flex()
                .gap(6.0)
                .children(row.into_iter().map(|(label, value, tint)| {
                    div()
                        .flex_1()
                        .min_w(0.0)
                        .px(8.0)
                        .py(4.0)
                        .bg(tinted(TINT, 0x0d), 9.0)
                        .col()
                        .leading(FACT_LEADING)
                        .child(
                            div()
                                .text_size(10.5)
                                .leading(FACT_LEADING)
                                .color(OVERLAY2)
                                .child(text(label)),
                        )
                        .child(
                            div()
                                .text_size(SMALL_SIZE)
                                .leading(FACT_LEADING)
                                .weight(SEMIBOLD)
                                .when_some(tint, Node::color)
                                .truncate()
                                .child(moving(value)),
                        )
                })),
        );
    }
    div().col().gap(6.0).children(rows)
}

fn hero(hero: Hero, at: &str) -> Node {
    let Hero {
        lead,
        name,
        lines,
        heading,
    } = hero;
    let words = |line: SharedString| if heading { moving(line) } else { text(line) };
    let named = if heading {
        div()
            .text_size(HEADING_SIZE)
            .weight(SEMIBOLD)
            .truncate()
            .child(words(name))
    } else {
        div().text_size(20.0).weight(BOLD).child(words(name))
    };
    let column = div()
        .flex_1()
        .min_w(0.0)
        .col()
        .gap(if heading { 3.0 } else { 4.0 })
        .child(named)
        .child(
            div()
                .col()
                .text_size(if heading { SMALL_SIZE } else { CAPTION })
                .leading(HERO_LEADING)
                .color(if heading { OVERLAY2 } else { SUBTEXT1 })
                .children(
                    lines
                        .into_iter()
                        .map(|line| div().truncate().child(words(line))),
                ),
        );
    match lead {
        Some(lead) => div()
            .flex()
            .items_center()
            .gap(HERO_LEAD_GAP)
            .child(lead_node(lead, at))
            .child(column),
        None => column,
    }
}

fn tile_meters(rows: Vec<tile::Meter>) -> Node {
    div().col().gap(7.0).children(rows.into_iter().map(|row| {
        div()
            .flex()
            .items_center()
            .gap(8.0)
            .text_size(CAPTION)
            .child(
                div()
                    .w(LABEL_W)
                    .flex_none()
                    .truncate()
                    .color(SUBTEXT1)
                    .child(text(row.label)),
            )
            .child(bar(row.fraction, row.color, row.mark))
            .child(
                div()
                    .min_w(VALUE_W)
                    .flex_none()
                    .flex()
                    .justify_end()
                    .nowrap()
                    .weight(SEMIBOLD)
                    .child(moving(row.value)),
            )
    }))
}

fn bar(fraction: f32, tint: u32, mark: Option<f32>) -> Node {
    let node = div()
        .flex_1()
        .min_w(0.0)
        .h(5.0)
        .clip()
        .bg(track(), PILL)
        .child(
            div()
                .h_full()
                .springy(fraction.clamp(0.0, 1.0))
                .bg(color(tint), PILL),
        );
    match mark {
        Some(mark) => div().flex_1().min_w(0.0).h(5.0).child(node.w_full()).child(
            div()
                .absolute()
                .top(-3.0)
                .left_share(mark.clamp(0.0, 1.0))
                .eases(Easing::Along, mark.clamp(0.0, 1.0), CONTENT_IN)
                .ml(-1.0)
                .w(2.0)
                .h(11.0)
                .bg(color(TEXT), PILL),
        ),
        None => node,
    }
}

fn cores(loads: Vec<f32>, tint: u32) -> Node {
    let inner = card::Size::Small.width() - 2.0 * PAD;
    let cell = (inner - CORE_GAP * (CORE_COLUMNS - 1) as f32) / CORE_COLUMNS as f32;
    div()
        .wrap()
        .gap(CORE_GAP)
        .children(loads.into_iter().map(move |load| {
            div()
                .w(cell)
                .h(8.0)
                .bg(color(tint), 2.5)
                .opacity(0.15 + load.clamp(0.0, 1.0) * 0.85)
        }))
}

fn legend(items: Vec<(Option<u32>, SharedString)>) -> Node {
    div()
        .flex()
        .gap(12.0)
        .text_size(CAPTION)
        .weight(SEMIBOLD)
        .color(SUBTEXT1)
        .children(items.into_iter().map(|(dot, words)| {
            div()
                .flex()
                .items_center()
                .gap(5.0)
                .nowrap()
                .when(dot.is_some(), |item| item.color(TEXT))
                .children(dot.map(|tint| div().size(7.0).flex_none().bg(color(tint), PILL)))
                .child(text(words))
        }))
}

fn volumes(key: String, items: Vec<Volume>) -> Node {
    let rows = div()
        .col()
        .children(items.into_iter().enumerate().map(|(index, volume)| {
            div()
                .flex_none()
                .when(index > 0, |row| row.rule(hairline()))
                .col()
                .gap(4.0)
                .py(6.0)
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .gap(10.0)
                        .text_size(CAPTION)
                        .leading(FACT_LEADING)
                        .child(
                            div()
                                .min_w(0.0)
                                .truncate()
                                .color(SUBTEXT1)
                                .child(moving(volume.mount)),
                        )
                        .child(
                            div()
                                .flex_none()
                                .nowrap()
                                .weight(SEMIBOLD)
                                .child(moving(volume.usage)),
                        ),
                )
                .child(div().flex().child(bar(volume.fraction, volume.color, None)))
        }));
    div().flex_1().min_h(0.0).scrolls(key).child(rows)
}

fn drives(items: Vec<Drive>) -> Node {
    div()
        .flex_none()
        .col()
        .gap(10.0)
        .pt(12.0)
        .rule(hairline())
        .child(
            div()
                .text_size(11.0)
                .weight(SEMIBOLD)
                .color(OVERLAY2)
                .child(text("DRIVES")),
        )
        .children(items.into_iter().map(|drive| {
            let total: f32 = drive
                .segments
                .iter()
                .map(|segment| segment.weight)
                .sum::<f32>()
                .max(f32::EPSILON);
            div()
                .col()
                .gap(6.0)
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .gap(10.0)
                        .text_size(CAPTION)
                        .color(SUBTEXT1)
                        .child(div().min_w(0.0).truncate().child(text(drive.name)))
                        .child(
                            div()
                                .flex_none()
                                .weight(SEMIBOLD)
                                .color(TEXT)
                                .child(text(drive.size).nowrap()),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .gap(2.0)
                        .h(8.0)
                        .clip()
                        .bg(track(), PILL)
                        .children(drive.segments.into_iter().map(move |segment| {
                            let piece = div().h_full().w(0.0).grow(segment.weight / total);
                            match segment.color {
                                Some(tint) => piece.bg(color(tint), 0.0),
                                None => piece,
                            }
                        })),
                )
        }))
}

fn entry_node(entry: Entry) -> Node {
    let clickable = entry.on_click.is_some();
    let lead = entry.lead.map(|lead| match lead {
        EntryLead::Glyph(path, tint) => div()
            .size(ENTRY_GLYPH)
            .flex_none()
            .children(path.map(|path| glyph(path, ENTRY_GLYPH, tint))),
        EntryLead::Dot(tint) => div().size(7.0).flex_none().bg(color(tint), PILL),
    });
    let content = div()
        .flex()
        .items_center()
        .gap(10.0)
        .px(ENTRY_BLEED)
        .py(5.0)
        .children(lead)
        .child(
            div()
                .flex_1()
                .min_w(0.0)
                .col()
                .leading(FACT_LEADING)
                .child(
                    div()
                        .truncate()
                        .text_size(SMALL_SIZE)
                        .leading(FACT_LEADING)
                        .weight(SEMIBOLD)
                        .when_some(entry.title_color, Node::color)
                        .child(text(entry.title)),
                )
                .when(!entry.detail.is_empty(), |words| {
                    words.child(
                        div()
                            .truncate()
                            .text_size(11.0)
                            .leading(FACT_LEADING)
                            .color(OVERLAY2)
                            .child(moving(entry.detail)),
                    )
                }),
        )
        .when(!entry.value.is_empty(), |line| {
            line.child(
                div()
                    .flex_none()
                    .nowrap()
                    .text_size(CAPTION)
                    .weight(SEMIBOLD)
                    .color(entry.value_color)
                    .child(moving(entry.value)),
            )
        });
    let row = div().flex_none().child(content);
    let row = match entry.chosen {
        Some(tint) => row.bg(tinted(tint, CHOSEN_ALPHA), CONTROL_RADIUS),
        None => row,
    };
    let row = if clickable {
        row.hover(CONTROL_RADIUS)
    } else {
        row
    };
    match entry.on_click {
        Some(handler) => row.on_click(handler),
        None => row,
    }
}

fn part(part: Part, id: &str, index: usize, span: usize) -> Node {
    match part {
        Part::Chart {
            series,
            grow,
            phase,
        } => div()
            .when(grow, |area| area.flex_1().min_h(CHART_H))
            .when(!grow, |area| {
                area.flex_none()
                    .h(if span > 1 { TALL_CHART_H } else { CHART_H })
            })
            .child(node::chart(series, phase).absolute().inset(0.0)),
        Part::Cores { loads, color } => cores(loads, color),
        Part::Meters {
            rows,
            scroll: false,
        } => tile_meters(rows).flex_none(),
        Part::Meters { rows, scroll: true } => div()
            .flex_1()
            .min_h(0.0)
            .scrolls(format!("{id}-meters-{index}"))
            .child(tile_meters(rows)),
        Part::Legend(items) => legend(items).flex_none(),
        Part::Facts(items) => facts(
            items
                .into_iter()
                .map(|(label, value)| (label, value, None))
                .collect(),
        )
        .flex_none(),
        Part::Hero { name, lines } => hero(
            Hero {
                lead: None,
                name,
                lines,
                heading: false,
            },
            &id,
        )
        .flex_none(),
        Part::Volumes(items) => volumes(format!("{id}-volumes"), items),
        Part::Drives(items) => drives(items),
        Part::Entries { entries, scroll } => {
            let list = div()
                .mx(-ENTRY_BLEED)
                .col()
                .gap(2.0)
                .glides()
                .children(entries.into_iter().map(entry_node));
            if scroll {
                div()
                    .flex_1()
                    .min_h(0.0)
                    .scrolls(format!("{id}-entries-{index}"))
                    .child(list)
            } else {
                list.flex_none()
            }
        }
        Part::Spacer => div().flex_1(),
    }
}

fn tile_node(tile: Tile) -> Node {
    let Tile {
        id,
        span,
        title,
        on_click,
        parts,
    } = tile;
    let mut parts = parts.into_iter().enumerate();
    let top: Vec<Node> = parts
        .by_ref()
        .take_while(|(_, piece)| !matches!(piece, Part::Spacer))
        .map(|(index, piece)| part(piece, &id, index, span))
        .collect();
    let bottom: Vec<Node> = parts
        .map(|(index, piece)| part(piece, &id, index, span))
        .collect();
    let node = card_surface()
        .w(card::Size::Small.width())
        .h(tile::height(span))
        .flex_none()
        .clip()
        .p(PAD)
        .col()
        .gap(PART_GAP)
        .children(title.map(|(words, value)| {
            div()
                .flex_none()
                .flex()
                .items_baseline()
                .justify_between()
                .gap(12.0)
                .child(div().text_size(15.0).weight(SEMIBOLD).child(text(words)))
                .children(value.map(|value| {
                    div()
                        .text_size(15.0)
                        .weight(SEMIBOLD)
                        .nowrap()
                        .color(value.color)
                        .child(moving(value.text))
                }))
        }))
        .children(top)
        .when(!bottom.is_empty(), |tile| {
            tile.child(
                div()
                    .flex_1()
                    .min_h(0.0)
                    .col()
                    .justify_end()
                    .gap(PART_GAP)
                    .children(bottom),
            )
        });
    match on_click {
        Some(handler) => node.hover(PANEL_RADIUS).on_click(handler),
        None => node,
    }
}

fn board(columns: Vec<Vec<Tile>>) -> Node {
    div()
        .flex()
        .justify_center()
        .items_start()
        .gap(card::GAP)
        .children(columns.into_iter().map(|column| {
            div()
                .col()
                .gap(card::GAP)
                .children(column.into_iter().map(tile_node))
        }))
}

pub(super) fn input(view: InputView) -> Node {
    const FIELD_ALPHA: u8 = 0x6b;
    let fill = if view.slim {
        tinted(CRUST, FIELD_ALPHA)
    } else {
        tinted(SURFACE1, CONTROL_ALPHA)
    };
    const LINE: f32 = 18.0;
    const PAD_X: f32 = 12.0;
    const LEAD_GLYPH: f32 = 16.0;
    const CLEAR_SIDE: f32 = 24.0;
    let (pad_y, side, corner) = if view.slim {
        (9.0, STEPPER_H, ROW_RADIUS)
    } else {
        (13.0, ICON_BUTTON, CONTROL_RADIUS)
    };
    let sends = !view.slim || view.send_glyph.is_some();
    let empty = view.text.is_empty();
    let typed = view.text.to_string();
    let (shown, caret) = match (empty, view.focused) {
        (true, true) => (format!("{CARET}{}", view.placeholder), 0..CARET.len()),
        (true, false) => (view.placeholder.to_string(), 0..0),
        (false, true) => {
            let at = typed.len();
            (format!("{typed}{CARET}"), at..at + CARET.len())
        }
        (false, false) => (typed, 0..0),
    };
    let accent = TextStyle {
        link: true,
        ..TextStyle::default()
    };
    let words = div()
        .when(empty, |words| words.color(OVERLAY2))
        .child(node::styled(shown, vec![(caret, accent)], Vec::new(), None));
    const STOP_SIDE: f32 = 11.0;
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
    let arrow = layer()
        .color(if ready { ACCENT } else { SUBTEXT1 })
        .children(
            view.send_glyph
                .clone()
                .map(|path| glyph(path, ICON_GLYPH, if ready { ACCENT } else { SUBTEXT1 })),
        )
        .when(view.send_glyph.is_none(), |send| send.child(text("↑")))
        .eases(Easing::Strength, 1.0 - lit, CONTENT_IN);
    let stop = layer()
        .bg(tinted(RED, ACCENT_TINT_ALPHA), corner)
        .child(div().size(STOP_SIDE).bg(color(RED), 2.5))
        .eases(Easing::Strength, lit, CONTENT_IN);
    let send = control(Some(resting(ready)), corner)
        .size(side)
        .flex_none()
        .child(stop)
        .child(arrow);
    let send = match (stopping, view.on_stop, view.on_send) {
        (true, Some(handler), _) | (false, _, Some(handler)) => send.on_click(handler),
        _ => send,
    };
    let inset = (LINE + 2.0 * pad_y - side) / 2.0;
    let led = view.glyph.map(|path| {
        div()
            .flex_none()
            .h(LINE + 2.0 * pad_y)
            .pl(PAD_X)
            .flex()
            .items_center()
            .child(glyph(path, LEAD_GLYPH, OVERLAY2))
    });
    let start = if led.is_some() { 0.0 } else { PAD_X };
    let clear = view.clear.map(|(path, handler)| {
        control(None, corner)
            .flex_none()
            .size(CLEAR_SIDE)
            .mb((LINE + 2.0 * pad_y - CLEAR_SIDE) / 2.0)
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
    div()
        .named(&format!("input-{}", view.placeholder))
        .yields()
        .eases(
            Easing::Strength,
            f32::from(u8::from(!view.away)),
            if view.away { CONTENT_OUT } else { CONTENT_IN },
        )
        .when(view.away, Node::inert)
        .when_some(view.on_focus, Node::on_click)
        .beams(view.busy)
        .bg(fill, CONTROL_RADIUS)
        .when(view.slim, |field| {
            field.depth(Depth::Sunken, CONTROL_RADIUS)
        })
        .types(CONTROL_RADIUS)
        .when(view.slim && view.focused, |field| {
            field.outline(tinted(ACCENT, 0x99), CONTROL_RADIUS)
        })
        .child(
            div()
                .flex()
                .items_end()
                .gap(8.0)
                .pr(inset)
                .children(led)
                .child(
                    div()
                        .flex_1()
                        .min_w(0.0)
                        .pl(start)
                        .pr(PAD_X)
                        .py(pad_y)
                        .child(
                            div()
                                .max_h(LINE * view.max_lines.max(1) as f32)
                                .clip()
                                .col()
                                .justify_end()
                                .text_size(SMALL_SIZE)
                                .line(LINE)
                                .child(words),
                        ),
                )
                .children(clear)
                .when(sends, |line| {
                    line.child(div().flex_none().pb(inset).child(send))
                }),
        )
}

fn gallery(view: GalleryView) -> Node {
    let title_line = (TITLE_SIZE * node::LEADING).round();
    let detail_line = (SMALL_SIZE * node::LEADING).round();
    let card_h = |lines: usize| {
        let words = (lines.max(1) as f32 * title_line + detail_line).max(gallery::MARK);
        3.0 * gallery::CARD_PAD + gallery::PICTURE_H + words
    };
    if view.cards.is_empty() {
        return div()
            .w(560.0)
            .h(98.0)
            .flex()
            .items_center()
            .justify_center()
            .color(SUBTEXT1)
            .child(text(view.empty));
    }
    let columns = gallery::columns(view.places);
    let width = gallery::width(view.places);
    let slots = view
        .cards
        .iter()
        .map(|card| card.slot + 1)
        .max()
        .unwrap_or(0)
        .max(view.places);
    let rows = slots.div_ceil(columns).max(1);
    let heights: Vec<f32> = (0..rows)
        .map(|row| {
            view.cards
                .iter()
                .filter(|card| card.slot / columns == row)
                .map(|card| card_h(card.lines))
                .fold(card_h(1), f32::max)
        })
        .collect();
    let tops: Vec<f32> = heights
        .iter()
        .scan(0.0, |top, height| {
            let at = *top;
            *top += height + gallery::CARD_GAP;
            Some(at)
        })
        .collect();
    let whole = heights.iter().sum::<f32>() + (rows - 1) as f32 * gallery::CARD_GAP;
    let seen = if rows > gallery::ROWS {
        gallery::ROWS as f32 * card_h(1) + (gallery::ROWS - 1) as f32 * gallery::CARD_GAP
    } else {
        whole
    };
    let offset = tops[view.first_row.min(rows - 1)]
        .min(whole - seen)
        .max(0.0);
    let place = |slot: usize| {
        let (row, column) = (slot / columns, slot % columns);
        (
            column as f32 * (gallery::CARD_W + gallery::CARD_GAP),
            tops[row],
            heights[row],
        )
    };
    let pill = view.picked.map(|slot| {
        let (x, y, h) = place(slot);
        div()
            .absolute()
            .left(x)
            .top(y)
            .w(gallery::CARD_W)
            .h(h)
            .glass(ROW_RADIUS)
            .named("gallery-pick")
            .eases(Easing::Shift { x: 1.0, y: 0.0 }, x, SELECTION_SPRING)
            .eases(Easing::Shift { x: 0.0, y: 1.0 }, y, SELECTION_SPRING)
    });
    let picked = view.picked;
    let cards = view.cards.into_iter().map(|card| {
        let (x, y, h) = place(card.slot);
        let key = card.key.to_string();
        let picture = div()
            .w(gallery::PICTURE_W)
            .h(gallery::PICTURE_H)
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .bg(tinted(CRUST, 0xcc), CONTROL_RADIUS)
            .outline(tinted(SURFACE1, CARD_BORDER_ALPHA), CONTROL_RADIUS)
            .child(match card.picture {
                Some(picture) => node::picture(picture, 0.0)
                    .size_full()
                    .rounded(CONTROL_RADIUS),
                None => mark(&card.mark, 48.0, 1.0, &format!("{key}-big")),
            });
        let name = div().text_size(TITLE_SIZE).weight(SEMIBOLD);
        let name = if card.lines > 1 { name } else { name.nowrap() };
        let detail = div()
            .flex()
            .items_center()
            .gap(6.0)
            .text_size(SMALL_SIZE)
            .color(SUBTEXT1)
            .children(
                card.flag
                    .map(|flag| div().size(7.0).flex_none().bg(color(flag), 3.5)),
            )
            .child(div().nowrap().child(text(card.detail)));
        let words = div()
            .flex_1()
            .min_w(0.0)
            .col()
            .child(name.child(text(card.name)))
            .child(detail);
        let node = div()
            .absolute()
            .left(x)
            .top(y)
            .w(gallery::CARD_W)
            .h(h)
            .p(gallery::CARD_PAD)
            .col()
            .gap(gallery::CARD_PAD)
            .opacity(card.presence.clamp(0.0, 1.0))
            .named(&key)
            .eases(Easing::Shift { x: 1.0, y: 0.0 }, x, SELECTION_SPRING)
            .eases(Easing::Shift { x: 0.0, y: 1.0 }, y, SELECTION_SPRING)
            .child(picture)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(gallery::MARK_GAP)
                    .child(mark(&card.mark, gallery::MARK, 1.0, &key))
                    .child(words),
            );
        let node = match card.on_hover {
            Some(handler) => node.on_hover(handler),
            None => node,
        };
        match card.on_click {
            Some(handler) if picked != Some(card.slot) => node.hover(ROW_RADIUS).on_click(handler),
            Some(handler) => node.on_click(handler),
            None => node,
        }
    });
    let content = div()
        .w(width)
        .h(whole)
        .flex_none()
        .named("gallery-content")
        .glides()
        .eases(Easing::Shift { x: 0.0, y: -1.0 }, offset, SELECTION_SPRING)
        .children(pill)
        .children(cards);
    let grid = div()
        .w(width)
        .h(seen)
        .flex_none()
        .scrolled_to("gallery", offset)
        .soft_edges()
        .on_rows(view.on_rows)
        .child(content);
    let caption = div()
        .w(width)
        .flex()
        .justify_center()
        .text_size(TITLE_SIZE)
        .weight(SEMIBOLD)
        .child(div().max_w(width).child(moving(view.caption)));
    let keys = (!view.keys.is_empty()).then(|| {
        div()
            .flex()
            .justify_center()
            .pt(4.0)
            .text_size(SMALL_SIZE)
            .color(SUBTEXT1)
            .gap(6.0)
            .children(
                view.keys
                    .into_iter()
                    .enumerate()
                    .flat_map(|(index, (key, does))| {
                        let parted = (index > 0).then(|| div().nowrap().child(text("·")));
                        parted.into_iter().chain([div()
                            .flex()
                            .gap(4.0)
                            .nowrap()
                            .child(div().weight(SEMIBOLD).color(TEXT).child(text(key)))
                            .child(text(does))])
                    }),
            )
    });
    div()
        .col()
        .items_center()
        .gap(gallery::GAP)
        .child(grid)
        .child(caption)
        .children(keys)
}

const SEARCH_ICON: f32 = 30.0;
const SEARCH_PICTURE_W: f32 = 56.0;
const SEARCH_SLOT_H: f32 = 40.0;
/// How strongly a square behind a glyph carries the glyph's color.
const WASH_ALPHA: u8 = 0x24;
const WASHED_GLYPH: f32 = 18.0;
const TAG_ALPHA: u8 = 0x29;
const TAG_H: f32 = 22.0;
/// Between a divided column's hairline and what it holds.
const DIVIDED_PAD: f32 = 16.0;
/// A field in a header, such as what to add to its list.
const HEADER_FIELD_W: f32 = 280.0;
const ROW_FIELD_W: f32 = 240.0;
/// Past the gap between a row's buttons.
const ROW_FIELD_GAP: f32 = 3.0;
const TAG_GLYPH: f32 = 14.0;
const ROW_MARK: f32 = 14.0;
const HEADING_MARK: f32 = 16.0;
const VALUE_LABEL_W: f32 = 60.0;
const KEYS_LABEL_W: f32 = 92.0;
const KEYS_STAGE_GAP: f32 = 14.0;
const KEYS_STAGE_PAD: f32 = 22.0;
const KEYS_NAME_W: f32 = 400.0;
/// A sheet of results, every group shown at once.
const SHEET_W: f32 = 1072.0;
const SHEET_COLUMNS: usize = 3;
const SHEET_GAP: f32 = 12.0;
const SHEET_HEAD_H: f32 = 30.0;
const SHEET_ROW_H: f32 = 34.0;
const SHEET_PAD: f32 = 8.0;
const SHEET_ICON: f32 = 24.0;
const SHEET_GLYPH: f32 = 14.0;

impl Blocks<'_, '_> {
    fn search(&mut self, mut view: SearchView) -> Node {
        const WIDTH: f32 = 560.0;
        const LIST_W: f32 = 400.0;
        const PANE_W: f32 = 460.0;
        const PANE_GAP: f32 = 10.0;
        const ROW_GAP: f32 = 2.0;
        let compact = view.compact;
        let (field_h, caret_h, field_glyph, row_h) = if compact {
            (34.0, 18.0, 15.0, 46.0)
        } else {
            (48.0, 22.0, 18.0, 48.0)
        };
        let section_h = (row_h + ROW_GAP) * SECTION_SHARE - ROW_GAP;
        let field = card_surface()
            .types(PANEL_RADIUS)
            .flex_none()
            .h(field_h)
            .px(if compact { 10.0 } else { 16.0 })
            .flex()
            .items_center()
            .gap(1.0)
            .text_size(if compact { TEXT_SIZE } else { HEADING_SIZE })
            .when_some(view.glyph.clone(), |field, path| {
                field.child(
                    div()
                        .flex_none()
                        .pr(if compact { 7.0 } else { 9.0 })
                        .child(glyph(path, field_glyph, OVERLAY2)),
                )
            });
        let focused = view.focused;
        let field = if view.query.is_empty() {
            field
                .when(focused, |field| field.child(node::caret(caret_h)))
                .child(
                    div()
                        .pl(4.0)
                        .color(OVERLAY2)
                        .child(text(view.placeholder.clone()).nowrap()),
                )
        } else {
            field
                .child(div().min_w(0.0).truncate().child(text(view.query.clone())))
                .when(focused, |field| field.child(node::caret(caret_h)))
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
            let nothing = sheet.cards.is_empty().then(|| {
                nothing_matches(if view.query.is_empty() {
                    view.empty.clone()
                } else {
                    format!("Nothing matches “{}”", view.query).into()
                })
            });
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
        let empty = match &table {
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
        let nothing = empty.then(|| {
            div()
                .absolute()
                .inset(0.0)
                .flex()
                .items_center()
                .justify_center()
                .color(SUBTEXT1)
                .child(text(if view.query.is_empty() {
                    view.empty.clone()
                } else {
                    format!("Nothing matches “{}”", view.query).into()
                }))
        });
        let held = match table {
            Some(table) => records::table(table),
            None => div().col().gap(ROW_GAP).glides().children(items),
        };
        let list = div()
            .flex_none()
            .when(fill, Node::w_full)
            .when(!fill, |list| list.w(width))
            .h(list_h);
        let list = if view.list_height.is_some() {
            list.scrolls("search-rows")
        } else {
            list.scrolled_to("search-rows", 0.0).on_rows(view.on_scroll)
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

fn nothing_matches(words: SharedString) -> Node {
    div()
        .absolute()
        .inset(0.0)
        .flex()
        .items_center()
        .justify_center()
        .color(SUBTEXT1)
        .child(text(words))
}

/// The cards of a sheet shared between columns of about the same height, scrolled to keep the
/// selected row in view while the keys move it.
fn sheet_node(sheet: Sheet, width: f32, height: f32) -> Node {
    let row_h = |row: &SheetRow| SHEET_ROW_H * if row.line.is_some() { 2.0 } else { 1.0 };
    let card_h = |card: &SheetCard| {
        SHEET_HEAD_H + 2.0 * SHEET_PAD + card.rows.iter().map(row_h).sum::<f32>()
    };
    let mut heights = [0.0_f32; SHEET_COLUMNS];
    let mut columns: [Vec<Node>; SHEET_COLUMNS] = Default::default();
    let mut selected_at = None;
    for card in sheet.cards {
        let column = (0..SHEET_COLUMNS)
            .min_by(|a, b| heights[*a].total_cmp(&heights[*b]))
            .unwrap_or(0);
        let top = heights[column];
        let mut y = top + SHEET_PAD + SHEET_HEAD_H;
        for row in &card.rows {
            if row.selected {
                selected_at = Some(y + SHEET_ROW_H / 2.0);
            }
            y += row_h(row);
        }
        heights[column] += card_h(&card) + SHEET_GAP;
        columns[column].push(sheet_card(card));
    }
    let content = heights.iter().copied().fold(0.0, f32::max) - SHEET_GAP;
    let grid =
        div()
            .w(width)
            .flex()
            .items_start()
            .gap(SHEET_GAP)
            .children(columns.into_iter().map(|cards| {
                div()
                    .flex_1()
                    .min_w(0.0)
                    .col()
                    .gap(SHEET_GAP)
                    .children(cards)
            }));
    let frame = div().w(width).h(height).soft_edges();
    let frame = match (sheet.follow, selected_at) {
        (true, Some(at)) => frame
            .scrolled_to(
                "search-sheet",
                (at - height / 2.0).clamp(0.0, (content - height).max(0.0)),
            )
            .on_rows(sheet.on_scroll),
        _ => frame.scrolls("search-sheet"),
    };
    frame.child(grid)
}

fn sheet_card(card: SheetCard) -> Node {
    let icon = match card.icon {
        RowIcon::Tinted(path, tint) => Some(
            div()
                .size(SHEET_ICON)
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .bg(tinted(tint, WASH_ALPHA), BADGE_RADIUS)
                .child(glyph(path, SHEET_GLYPH, tint)),
        ),
        _ => None,
    };
    let head = div()
        .flex_none()
        .h(SHEET_HEAD_H)
        .px(6.0)
        .flex()
        .items_center()
        .gap(8.0)
        .children(icon)
        .child(
            div()
                .flex_1()
                .min_w(0.0)
                .truncate()
                .text_size(TEXT_SIZE)
                .weight(SEMIBOLD)
                .child(text(card.title)),
        )
        .child(
            div()
                .flex_none()
                .text_size(SMALL_SIZE)
                .color(OVERLAY2)
                .child(moving(card.count).nowrap()),
        );
    card_surface().col().p(SHEET_PAD).child(head).child(
        div()
            .col()
            .glides()
            .children(card.rows.into_iter().map(sheet_row)),
    )
}

fn sheet_row(row: SheetRow) -> Node {
    let tint = if row.selected { TEXT } else { SUBTEXT1 };
    let name = div()
        .flex_1()
        .min_w(0.0)
        .flex()
        .items_center()
        .gap(FLAG_GAP)
        .child(
            div()
                .min_w(0.0)
                .truncate()
                .text_size(TEXT_SIZE)
                .color(tint)
                .child(text(row.name)),
        )
        .when(!row.flags.is_empty(), |name| name.child(flags(row.flags)));
    let line = div()
        .flex_none()
        .h(SHEET_ROW_H)
        .px(6.0)
        .flex()
        .items_center()
        .gap(10.0)
        .child(name)
        .children(row.trail.into_iter().map(trail_node))
        .on_click(row.on_click)
        .on_hover(row.on_hover);
    let line = if row.selected {
        line.glass(ROW_RADIUS)
    } else {
        line.hover(ROW_RADIUS)
    };
    let under = row.line.map(|(words, button)| {
        div()
            .flex_none()
            .h(SHEET_ROW_H)
            .px(6.0)
            .flex()
            .items_center()
            .gap(8.0)
            .child(
                div()
                    .flex_1()
                    .min_w(0.0)
                    .truncate()
                    .mono()
                    .text_size(SMALL_SIZE)
                    .color(OVERLAY2)
                    .child(text(words)),
            )
            .child(buttons_shown(
                ButtonRow {
                    lead: None,
                    buttons: vec![button],
                    compact: true,
                    indent: 0.0,
                    menu: None,
                    end: false,
                    fill: false,
                    labels: false,
                },
                true,
            ))
    });
    div().col().child(line).children(under)
}

const FLAG: f32 = 13.0;
const FLAG_GAP: f32 = 6.0;
/// Between a search note's glyph and its words.
const NOTE_GAP: f32 = 6.0;

/// Small glyphs after a name, such as how a keybind behaves.
fn flags(flags: Vec<(std::path::PathBuf, u32)>) -> Node {
    div().flex_none().flex().items_center().gap(4.0).children(
        flags
            .into_iter()
            .map(|(path, tint)| glyph(path, FLAG, tint)),
    )
}

const CAP_H: f32 = 24.0;
const CAP_PAD: f32 = 7.0;
const CAP_GAP: f32 = 4.0;
const CAP_GLYPH: f32 = 13.0;
const LARGE_CAP_H: f32 = 44.0;
const LARGE_CAP_PAD: f32 = 14.0;
const LARGE_CAP_GAP: f32 = 8.0;
const LARGE_CAP_GLYPH: f32 = 20.0;

/// Keys as raised caps side by side, at a row's size or large.
fn keycaps(keys: Keys, large: bool) -> Node {
    let (height, pad, gap, size, mark, radius) = if large {
        (
            LARGE_CAP_H,
            LARGE_CAP_PAD,
            LARGE_CAP_GAP,
            HEADING_SIZE,
            LARGE_CAP_GLYPH,
            CONTROL_RADIUS,
        )
    } else {
        (CAP_H, CAP_PAD, CAP_GAP, CAPTION, CAP_GLYPH, BADGE_RADIUS)
    };
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(gap)
        .children(keys.into_iter().map(|cap| {
            let raised = div()
                .flex_none()
                .h(height)
                .min_w(height)
                .px(pad)
                .flex()
                .items_center()
                .justify_center()
                .gap(CAP_GAP)
                .rest(Rest::Raised, radius)
                .text_size(size)
                .weight(SEMIBOLD);
            match cap {
                Keycap::Held(words) => raised.color(SUBTEXT1).child(text(words).nowrap()),
                Keycap::Key(words) => raised.color(TEXT).child(text(words).nowrap()),
                Keycap::Glyph(path, tip) => raised.child(glyph(path, mark, TEXT)).tip(tip),
                Keycap::Labelled(path, words) => raised
                    .color(TEXT)
                    .child(glyph(path, mark, TEXT))
                    .child(text(words).nowrap()),
                Keycap::Through => div()
                    .flex_none()
                    .text_size(size)
                    .color(OVERLAY1)
                    .child(text("…")),
            }
        }))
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

/// A glyph in its color on a square washed in it.
fn washed(path: std::path::PathBuf, tint: u32) -> Node {
    div()
        .size(SEARCH_ICON)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .bg(tinted(tint, WASH_ALPHA), ROW_RADIUS)
        .child(glyph(path, WASHED_GLYPH, tint))
}

pub(super) fn chip(chip: Chip) -> Node {
    if chip.wide {
        return div()
            .w_full()
            .h(CONTROL_H)
            .flex()
            .items_center()
            .justify_center()
            .bg(tinted(chip.color, TAG_ALPHA), CONTROL_RADIUS)
            .text_size(CAPTION)
            .weight(BOLD)
            .color(chip.color)
            .child(moving(chip.label).nowrap())
            .when(chip.busy, |node| node.beams(true));
    }
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(5.0)
        .h(TAG_H)
        .pl(if chip.glyph.is_some() { 6.0 } else { 8.0 })
        .pr(8.0)
        .bg(tinted(chip.color, TAG_ALPHA), BADGE_RADIUS)
        .text_size(CAPTION)
        .weight(SEMIBOLD)
        .color(chip.color)
        .children(chip.glyph.map(|path| glyph(path, TAG_GLYPH, chip.color)))
        .child(text(chip.label).nowrap())
        .when(chip.busy, |node| node.beams(true))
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
