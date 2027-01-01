use std::{collections::HashMap, path::PathBuf};

use super::{
    buttons::{action, pick},
    calendar::calendar,
    frame::frame,
    gallery::gallery,
    header::{card_title, path_header},
    input::input,
    item::settling,
    marks::chip,
    meter::{meter, meters_row},
    route::route,
    slider::{segments_row, slider},
    surface::card_surface,
    text::{empty, hero, text_block, warning},
    tile::board,
};
use crate::{
    bar::tabs_width,
    components::{
        card::{
            RAISED_GAP, Size, Title, {self},
        },
        prompt::PromptView,
    },
    gpu::{
        accordion,
        node::{self, Node, Painting, div},
        panel::{BODY, GROW_COMING, GROW_LEAVING, GROW_SHEET},
        records,
        widget::tinted,
    },
    panel::{Block, Grow, Handler, Header, PanelView, Passing, SharedString, Split},
    theme::{CARD_BORDER_ALPHA, SURFACE1},
    ui::{BLOCK_GAP, CARD_PAD, HEADER_GAP, HEADER_H, INSET, PANEL_RADIUS, TIGHT_INSET},
};

/// Between the rows of [`Block::Rows`].
const ROWS_GAP: f32 = 2.0;
/// Between one of [`Block::Staggered`]'s blocks starting to rise and the next.
const STAGGER: std::time::Duration = std::time::Duration::from_millis(60);
const SWITCH_GAP: f32 = 8.0;
const SWITCHES_PER_ROW: usize = 4;
const PASSING_GAP: f32 = 96.0;
/// How strongly a view growing out of a card carries the card's colour, as the card shows it.
const GROW_WASH_ALPHA: u8 = 0x2e;
/// How far a view growing out of another has come before what is drawn is near enough where it
/// will end for clicks to reach it, so the panel answers again before it has quite settled.
const SETTLED: f32 = 0.7;
/// Between a divided column's hairline and what it holds.
const DIVIDED_PAD: f32 = 16.0;

/// A list opened from an anchored chip, with what closes it.
pub struct Popover {
    pub anchor: SharedString,
    pub list: Node,
    pub on_toggle: Handler,
    pub open: bool,
    pub opens: Opens,
}

/// What a popover opens from, and where it stands from it.
pub enum Opens {
    /// Under it, with their right edges together.
    Under,
    /// Over it, centred: a chip saying this, drawn as a strip or not.
    Chip(SharedString, bool),
    /// Over it and around it, with their right ends together: a collapsed field.
    Field {
        /// Its glyph and how large.
        glyph: Option<(PathBuf, f32)>,
        /// The glyph is that of the button at its end rather than what leads it.
        sends: bool,
        /// It holds something.
        lit: bool,
        wrong: bool,
    },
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
    /// Which collapsed fields had no room to open in place when last laid out.
    pub cramped: HashMap<SharedString, bool>,
    /// The collapsed fields, with how wide each opens.
    pub collapsing: Vec<(SharedString, f32)>,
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
        // A panel that is all foot has nothing to stand apart from.
        let foot_gap = if blocks.is_empty() && passing.is_none() {
            0.0
        } else {
            BLOCK_GAP
        };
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
                    column.min_h(0.0).scrolls(BODY).soft_edges().spills(inset)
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
                .spills(inset)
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
                    .child(div().h(foot_gap).flex_none())
                    .child(div().flex_none().col().gap(BLOCK_GAP).children(foot))
            })
    }

    pub(in crate::gpu) fn all(&mut self, blocks: Vec<Block>, at: &str) -> Vec<Node> {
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
            Block::Columns(Split::Balanced { level }, blocks) => self.balanced(blocks, level, at),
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
            Block::Bar(height, parts) => records::parts_bar(parts, height),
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
            Block::Picks(view) => accordion::picks(view, self.check.as_ref()),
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
            Block::Transcript(view) => self.transcript(view, at),
            Block::Timeline(view) => records::timeline(view),
            Block::Route(stops) => route(stops),
            Block::Ledger(view) => records::ledger(view, at),
            Block::Table(view) => records::table(view),
            Block::Prompt(_) => div(),
        }
    }

    pub(super) fn card(
        &mut self,
        title: Option<Title>,
        size: Size,
        blocks: Vec<Block>,
        at: &str,
    ) -> Node {
        // Nothing to show stands in the middle of the card, however tall the one beside it makes it.
        let bare = matches!(blocks[..], [Block::Empty(_)]);
        let children = self
            .all(blocks, at)
            .into_iter()
            .map(|child| if bare { child.grow(1.0) } else { child });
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
    fn balanced(&mut self, blocks: Vec<Block>, stretch: bool, at: &str) -> Node {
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
            cards.into_iter().enumerate().map(move |(index, card)| {
                if stretch && index == last {
                    card.grow(1.0)
                } else {
                    card
                }
            })
        };
        let [left, right] = sides;
        let row = div()
            .flex()
            .when(!stretch, Node::items_start)
            .gap(card::GAP)
            .child(div().col().gap(card::GAP).children(level(left)));
        if right.is_empty() {
            row
        } else {
            row.child(div().col().gap(card::GAP).children(level(right)))
        }
    }
}
