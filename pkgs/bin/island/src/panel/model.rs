//! The panel: a header and the blocks a feature describes it with, laid out from components.
//! Blocks are general; nothing here knows which feature uses them, and each draws through its own
//! component.

use std::{
    cell::Cell,
    hash::{DefaultHasher, Hash, Hasher},
    mem::discriminant,
    path::PathBuf,
    rc::Rc,
};

use smol_str::SmolStr as SharedString;

use super::{
    Accordion, Actions, CalendarView, Chip, Code, Dropdown, EmptyView, FrameView, GalleryView,
    Heading, InputView, Item, Lead, Mark, Meter, MeterShape, Picks, Piece, PlayerView, PromptView,
    RowKind, SearchView, Series, Share, Slider, Stop, Swatches, TabLabel, Text, Tone, Transcript,
    Turn, Ui, Unfolding,
};
use crate::components::{
    card,
    chart::Phase,
    empty,
    ledger::Ledger,
    list::ROWS,
    table::{Cell as TableCell, Row as TableRow, Table},
    tabs,
    tile::Tile,
    timeline::Timeline,
};

pub type Handler = Rc<dyn Fn(&mut dyn Ui)>;

pub fn on(handler: impl Fn(&mut dyn Ui) + 'static) -> Handler {
    Rc::new(handler)
}

pub type Point = Rc<dyn Fn(Option<(f32, f32)>, &mut dyn Ui)>;

pub struct Button {
    pub label: SharedString,
    pub glyph: Option<PathBuf>,
    /// Shows its label beside its glyph, rather than as its tooltip.
    pub labelled: bool,
    pub bare: bool,
    pub active: bool,
    pub toggle: bool,
    /// Every label the button can show, when it changes label, so it keeps one width.
    pub fits: Vec<SharedString>,
    pub busy: bool,
    /// A button that sometimes has nothing to do stays in place, drawn as inactive, so the header
    /// keeps its size.
    pub enabled: bool,
    pub on_click: Handler,
}

impl Button {
    pub fn new(label: impl Into<SharedString>, on_click: Handler) -> Self {
        Self {
            label: label.into(),
            glyph: None,
            labelled: false,
            bare: false,
            active: false,
            toggle: false,
            fits: Vec::new(),
            busy: false,
            enabled: true,
            on_click,
        }
    }

    pub fn glyph(self, glyph: Option<PathBuf>) -> Self {
        Self { glyph, ..self }
    }

    pub fn labelled(self) -> Self {
        Self {
            labelled: true,
            ..self
        }
    }

    pub fn bare(self) -> Self {
        Self { bare: true, ..self }
    }

    pub fn active(self, active: bool) -> Self {
        Self { active, ..self }
    }

    pub fn enabled(self, enabled: bool) -> Self {
        Self { enabled, ..self }
    }
}

pub enum Header {
    Tabs,
    /// A title after the fainter ones leading to it, such as a menu inside other menus.
    Path(Vec<SharedString>),
    Views(Views),
    None,
}

/// What sits at the start of a header with tabs: a mark, with a faint line over a title beside it,
/// such as who a panel is about and what it is doing.
pub struct HeaderLead {
    /// Without one, the title stands alone.
    pub mark: Option<Mark>,
    pub size: f32,
    pub overline: SharedString,
    /// After the faint line, each part in its color, such as an answer still missing.
    pub after: Vec<(SharedString, u32)>,
    pub title: SharedString,
    /// Fainter and smaller, after the title, such as what it adds up to.
    pub detail: SharedString,
    /// Larger than the text around it, from `ui`'s sizes.
    pub title_size: Option<f32>,
    /// The title in this color, such as what it says going well or wrong.
    pub title_color: Option<u32>,
    pub on_click: Option<Handler>,
    pub on_point: Option<Point>,
}

pub struct Views {
    /// At the start of the row, before the centred tabs; the header grows to fit it.
    pub lead: Option<HeaderLead>,
    pub tabs: Vec<TabLabel>,
    pub selected: usize,
    pub on_select: tabs::Select,
    /// Beside the tabs in a page's row, in order, such as which of a view's items to show.
    pub picks: Vec<Dropdown>,
    /// A choice of a few, as tabs, at the end of the header rather than its middle, such as how
    /// a view's list is sorted.
    pub segments: Option<Segments>,
    /// A one-line field before the buttons, such as what to add to the view's list.
    pub field: Option<InputView>,
    pub buttons: Vec<Button>,
    /// After the buttons in a page's row, in a strip of their own, each group parted from the next
    /// by a line and each button named by its tooltip.
    pub icons: Vec<Vec<IconButton>>,
    /// The view being left, while the picked one slides in over it. For a page's row, the view
    /// grows out of it or back into it under the panel's tabs, which stay.
    pub passing: Option<Passing>,
    /// A way back before the lead, for a view opened from another.
    pub back: Option<Handler>,
    /// Words before the buttons saying how the view stands, such as what it is busy with.
    pub status: Option<HeaderStatus>,
    /// A page's row stands in the middle, such as tabs alone over what they switch.
    pub centered: bool,
}

pub struct HeaderStatus {
    pub text: SharedString,
    /// After the words, brighter, such as how long it has run.
    pub figure: Option<SharedString>,
    pub color: u32,
    /// A pulse before the words while what they say is under way.
    pub busy: bool,
}

pub struct Segments {
    pub labels: Vec<TabLabel>,
    pub selected: usize,
    pub on_select: tabs::Select,
}

/// One view moving out as another comes in, as their tabs sit side by side.
pub struct Passing {
    pub blocks: Vec<Block>,
    /// How far across, 0 to 1.
    pub at: f32,
    /// The view coming in has its tab to the right of the one leaving.
    pub rightwards: bool,
    /// How wide the leaving view was as it started leaving, kept across frames: the panel is
    /// already changing size, and it has to clear what it passes.
    pub width: Rc<Cell<Option<f32>>>,
    /// Grows out of a part of the view it replaces, or shrinks back into one, rather than sliding.
    pub grow: Option<Grow>,
    /// The header of the view leaving, which leaves with it as one grows out of the other.
    pub views: Option<Box<Views>>,
}

/// A view opened from a part of another, such as a tool from its card: it grows out of the part
/// named `anchor`, and going `back` it shrinks into it again.
#[derive(Clone)]
pub struct Grow {
    pub anchor: SharedString,
    pub back: bool,
    /// The color the part it grows out of is washed in, which it carries as it grows.
    pub tint: Option<u32>,
}

/// Shows its glyph, with its label as the tooltip; without a glyph, its label.
pub struct IconButton {
    pub glyph: Option<PathBuf>,
    /// Its glyph's color, filling the button while active, as the session's actions are drawn. A
    /// button showing its label is tinted in it at rest, its label in it, such as one forcing
    /// something.
    pub color: Option<u32>,
    pub label: SharedString,
    pub active: bool,
    pub badge: Option<SharedString>,
    /// Drawn as inactive and not answering clicks, such as while what it does is under way.
    pub enabled: bool,
    /// The moving border, while what it started runs.
    pub busy: bool,
    pub on_click: Handler,
}

impl IconButton {
    pub fn text(label: impl Into<SharedString>, active: bool, on_click: Handler) -> Self {
        Self {
            glyph: None,
            color: None,
            label: label.into(),
            active,
            badge: None,
            enabled: true,
            busy: false,
            on_click,
        }
    }
}

/// What sits at the start of a row of buttons, the buttons then keeping to its end.
pub enum RowLead {
    Chip(Chip),
    /// Quiet words, such as what the buttons are about.
    Note(SharedString),
    /// Apart from the others, such as a way past what they do.
    Button(IconButton),
    /// What the buttons act on, as an item with what it holds, such as a name with its source.
    Item(Box<Item>, Vec<Block>),
}

pub struct ButtonRow {
    /// Before the buttons, which then stand at the row's end.
    pub lead: Option<RowLead>,
    pub buttons: Vec<IconButton>,
    /// Control-sized and closer together, such as a message's actions.
    pub compact: bool,
    /// From the left, such as to line up with an item's text past its lead.
    pub indent: f32,
    /// A menu of further actions at the row's far end.
    pub menu: Option<Actions>,
    /// At the row's far end, such as actions closing what is shown.
    pub end: bool,
    /// The buttons share the row's width evenly, such as a choice between two that end something.
    pub fill: bool,
    /// Each button shows its label beside its glyph, its color only on the glyph, such as
    /// suggestions told apart by their glyphs.
    pub labels: bool,
}

/// Lines of history over a shared ceiling, as wide as their place and this tall.
pub struct ChartView {
    pub series: Vec<Series>,
    pub height: f32,
    /// The clock of a history sampled on its own; otherwise the system sampler sets the pace.
    pub phase: Option<Phase>,
}

/// Something lying over a placed block.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cover {
    /// Left, top, width and height, from the block's own top left.
    pub rect: [f32; 4],
    /// How much of what is under it it hides, from 0 to 1.
    pub by: f32,
}

/// Where a block sits in a [`Block::Placed`], and how faded.
pub struct Place {
    /// From both sides.
    pub inset: f32,
    /// Moved this far right, such as a card sliding out.
    pub offset: f32,
    /// What lies over it, which it does not show through.
    pub covers: [Cover; 2],
    pub y: f32,
    pub height: f32,
    pub opacity: f32,
    /// Drawn this tall, its bottom at the place's, and cut to the place, such as the edge of a
    /// card showing below another.
    pub drawn: Option<f32>,
    /// On its way out, so the pointer goes through it to what takes its place.
    pub leaving: bool,
}

/// Views side by side, such as those a panel's tabs turn between, as tall as the one shown.
pub struct Pages {
    pub width: f32,
    pub shown: usize,
    /// How far along them it is while they slide, 1 a page.
    pub at: f32,
    /// Each keeps its place, one out of view left empty, so none is taken for new as a slide ends.
    pub pages: Vec<Vec<Block>>,
}

/// Blocks each at its own place, such as cards sliding and fading as a list changes.
pub struct Placed {
    pub width: f32,
    pub height: f32,
    /// Shows this much and scrolls the rest.
    pub visible: Option<f32>,
    /// How tall it is once what it holds stops moving. Its scroll edges show only for what this
    /// leaves out of view, not for blocks passing on their way somewhere.
    pub still: f32,
    /// While set, it scrolls no further than this, so as this comes down to nothing it eases back
    /// to the top.
    pub rewind: Option<f32>,
    /// How far past its sides what it scrolls still shows, such as cards sliding off to the
    /// island's edges.
    pub aside: f32,
    /// How far past its edges the shadows of what it scrolls still show.
    pub spill: f32,
    /// Set for the rows of one list, the hover then gliding from one to the next.
    pub list: Option<Listed>,
    /// Back to front.
    pub blocks: Vec<(Place, Block)>,
}

/// What the rows of one list share while they are each placed.
#[derive(Default)]
pub struct Listed {
    /// Names how far down it is scrolled, wherever it is drawn.
    pub scroll: SharedString,
    pub glass: Option<Glass>,
    pub seek: Option<Seek>,
}

/// Lit glass under the row the keys are on.
pub struct Glass {
    pub y: f32,
    pub height: f32,
    pub opacity: f32,
}

/// The list scrolling on its own to bring something into view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seek {
    /// How far down it is to end.
    pub to: f32,
    /// How much of what is left of the way it goes this frame, from 0 to 1.
    pub share: f32,
}

/// A name over fainter lines, optionally beside a lead, such as a host on a tile or what is under
/// way over how far it has got.
pub struct Hero {
    pub lead: Option<Lead>,
    pub name: SharedString,
    pub lines: Vec<SharedString>,
    /// The name at a heading's size, as a panel's title, its words and the lines morphing as
    /// they change; otherwise larger and still.
    pub heading: bool,
}

pub struct ActionTile {
    pub glyph: Option<PathBuf>,
    pub label: SharedString,
    /// How what it switches is now, such as how many are connected; it then shows as a switch,
    /// armed while on.
    pub state: Option<SharedString>,
    /// Its fill while armed.
    pub color: u32,
    pub armed: bool,
    pub on_click: Handler,
}

/// Something needing a look, such as a battery running low, with the value that raised it.
pub struct Warning {
    pub glyph: Option<PathBuf>,
    pub label: SharedString,
    pub value: SharedString,
    pub color: u32,
    pub on_click: Option<Handler>,
}

/// How [`Block::Columns`] shares its blocks between columns.
pub enum Split {
    /// Cards shared between two columns of about the same height, each named by its title. With
    /// `level`, each column's last card stretches so both columns end together.
    Balanced { level: bool },
    /// The first block this wide and the rest sharing what is left, all this tall, such as a list
    /// beside what is picked in it.
    Lead { width: f32, height: f32 },
    /// The last block this wide, parted from the rest by a hairline and centred down it, such as a
    /// figure summing up what is beside it.
    Trail { width: f32 },
}

pub enum Block {
    Card(Option<card::Title>, card::Size, Vec<Block>),
    /// Side by side, this far apart.
    Row(f32, Vec<Block>),
    /// This many equal columns, this far apart across and down, filled a row at a time; cells line
    /// up at the top.
    Grid(usize, [f32; 2], Vec<Block>),
    /// Equal columns side by side, parted by hairlines, such as figures in a strip.
    Divided(Vec<Block>),
    /// A hairline across, parting what is over it from what is under it.
    Rule,
    /// Chips on a line of their own, wrapping onto more.
    Chips(Vec<Chip>),
    /// A bar across of tinted parts laid end to end, each a share of the whole, such as how far
    /// something has come, and how thick it is.
    Bar(f32, Vec<(f32, u32)>),
    /// This tall of what it holds, the rest scrolling under soft edges, such as a long list in a
    /// card of a set height.
    Scrolled(SharedString, f32, Vec<Block>),
    /// One under another, close together, such as a list's rows.
    Rows(Vec<Block>),
    /// One under another, a block's gap apart, each rising in after the one before the first time
    /// they show, such as a card's parts as its panel opens. With `glides` they are a list's rows,
    /// the hover gliding from one to the next.
    Staggered {
        glides: bool,
        blocks: Vec<Block>,
    },
    /// Views side by side, one shown at a time.
    Pages(Pages),
    /// The blocks go under its title.
    Item(Item, Vec<Block>),
    /// Rows in one card, each opening in place.
    Accordion(Accordion),
    /// Blocks opening in place on their own.
    Unfolding(Unfolding),
    /// A section's name, with what acts on all of it.
    Heading(Heading),
    /// Choices side by side, picked in place.
    Picks(Picks),
    /// Colors to pick one from.
    Swatches(Swatches),
    /// Blocks on a surface of their own, such as one of many in a grid, or a message.
    Frame(FrameView, Vec<Block>),
    Placed(Placed),
    Slider(Slider),
    /// A level and its recent peak, both 0 to 1.
    Segments(f32, f32),
    Text(Text),
    Search(SearchView),
    Gallery(GalleryView),
    Calendar(CalendarView),
    Meter(Meter),
    Player(PlayerView),
    /// Columns of tiles.
    Board(Vec<Vec<Tile>>),
    Buttons(ButtonRow),
    Actions(Vec<ActionTile>),
    /// Tiles sharing the width, the armed one chosen, such as devices to switch to.
    Tiles(Vec<ActionTile>),
    Code(Code),
    Input(InputView),
    Transcript(Transcript),
    /// Side by side, as the split says.
    Columns(Split, Vec<Block>),
    /// A large name over fainter lines, as a tile shows a host.
    Hero(Hero),
    /// Lanes along one stretch of time from now.
    Timeline(Timeline),
    /// The steps of what the view follows, as cards across, such as a build's.
    Route(Vec<Stop>),
    Ledger(Ledger),
    Table(Table),
    /// A small card over the whole panel asking for something, wherever it is in the blocks.
    Prompt(PromptView),
    /// A page's own views and their buttons, in a row at its top, for a tab of the panel that has
    /// views of its own.
    Views(Views),
    /// Action tiles that are switches, with their states, four to a row.
    Switches(Vec<ActionTile>),
    /// In a row that wraps.
    Warnings(Vec<Warning>),
    /// This many to a row; rings take as many as fit.
    Meters(usize, Vec<Meter>),
    Chart(ChartView),
    /// What a space shows while it has nothing in it.
    Empty(EmptyView),
}

pub struct PanelView {
    pub header: Header,
    pub blocks: Vec<Block>,
    /// Shows what fits and scrolls the rest, such as a conversation; otherwise the panel is as
    /// tall as what it shows.
    pub scroll: bool,
}

impl PanelView {
    /// How wide it has to be to show its widest block whole, with its own inset, where that
    /// block keeps a set width, such as a grid of cards.
    pub fn room(&self) -> Option<f32> {
        let inset = match self.header {
            Header::None => crate::ui::TIGHT_INSET,
            _ => crate::ui::INSET,
        };
        self.blocks
            .iter()
            .filter_map(Block::room)
            .reduce(f32::max)
            .map(|room| room + 2.0 * inset)
    }
}

impl Block {
    /// The width it keeps whatever room it is given, for one wider than panels usually are.
    fn room(&self) -> Option<f32> {
        match self {
            Block::Gallery(view) => Some(crate::components::gallery::width(view.places)),
            _ => None,
        }
    }

    pub fn note(text: impl Into<SharedString>) -> Self {
        Block::Text(Text::new(Tone::Note, text))
    }

    /// A space with nothing in it, without a button and as tall as what it shows.
    pub fn empty(
        glyph: Option<PathBuf>,
        title: impl Into<SharedString>,
        text: impl Into<SharedString>,
    ) -> Self {
        Block::Empty(EmptyView::new(glyph, title, text))
    }

    /// What a panel shows in place of everything it is for, in the room each such panel keeps.
    pub fn empty_panel(
        glyph: Option<PathBuf>,
        title: impl Into<SharedString>,
        text: impl Into<SharedString>,
    ) -> Self {
        Block::Empty(EmptyView {
            min_width: Some(empty::PANEL_W),
            ..EmptyView::new(glyph, title, text).high(empty::PANEL_H)
        })
    }

    /// A grid with the usual gaps.
    pub fn grid(columns: usize, blocks: Vec<Block>) -> Self {
        Block::Grid(columns, [GRID_GAP; 2], blocks)
    }

    pub fn heading(text: impl Into<SharedString>) -> Self {
        Block::Text(Text::new(Tone::Heading, text))
    }

    pub fn caption(text: impl Into<SharedString>, color: u32) -> Self {
        Block::Text(Text::new(Tone::Caption(color), text))
    }

    /// Whether it, or anything in it, is a conversation the panel should follow to its end.
    pub fn follows_end(&self) -> bool {
        match self {
            Block::Transcript(_) => true,
            Block::Card(_, _, blocks)
            | Block::Row(_, blocks)
            | Block::Columns(_, blocks)
            | Block::Grid(_, _, blocks)
            | Block::Divided(blocks)
            | Block::Frame(_, blocks)
            | Block::Item(_, blocks) => blocks.iter().any(Block::follows_end),
            _ => false,
        }
    }

    /// Names a card in balanced columns across frames: its title, or else its place.
    pub(super) fn balanced_key(&self, index: usize) -> SharedString {
        match self {
            Block::Card(Some(title), _, _) => title.text.clone(),
            _ => SharedString::from(format!("card-{index}")),
        }
    }

    fn hash_shape(&self, hasher: &mut DefaultHasher) {
        discriminant(self).hash(hasher);
        match self {
            Block::Calendar(_)
            | Block::Slider(_)
            | Block::Segments(..)
            | Block::Rule
            | Block::Heading(_)
            | Block::Swatches(_)
            | Block::Bar(..) => {}
            // They wrap, so what they say decides how many lines they take.
            Block::Chips(chips) => {
                for chip in chips {
                    chip.label.hash(hasher);
                }
            }
            // Words that wrap decide how many lines they take.
            Block::Text(text) => {
                text.lines.hash(hasher);
                let wraps = matches!(text.tone, Tone::Body | Tone::Reading | Tone::Caption(_));
                if wraps && text.lines != Some(1) {
                    text.text.hash(hasher);
                }
            }
            // Opening changes its height, so the panel is measured again as it opens.
            Block::Accordion(view) => {
                for row in &view.rows {
                    row.shown.to_bits().hash(hasher);
                    match &row.kind {
                        RowKind::Opens(opens) => {
                            opens.open.to_bits().hash(hasher);
                            for block in &opens.held {
                                block.hash_shape(hasher);
                            }
                        }
                        RowKind::Line(item) => item.trail.len().hash(hasher),
                    }
                }
            }
            Block::Unfolding(view) => {
                view.open.to_bits().hash(hasher);
                for block in view.over.iter().chain(&view.blocks) {
                    block.hash_shape(hasher);
                }
            }
            // Those as wide as their words wrap, so what they say decides how many lines they take.
            Block::Picks(view) => {
                discriminant(&view.share).hash(hasher);
                match view.share {
                    Share::Even => {}
                    Share::Words => {
                        for pick in &view.picks {
                            pick.label.hash(hasher);
                        }
                    }
                    Share::Rows(_) => {
                        for pick in &view.picks {
                            (&pick.label, &pick.detail).hash(hasher);
                        }
                    }
                }
            }
            // What it shows decides its size, not where its blocks are in their motion.
            Block::Placed(placed) => placed
                .visible
                .unwrap_or(placed.height)
                .to_bits()
                .hash(hasher),
            Block::Meter(meter) => (meter.level.is_some(), discriminant(&meter.shape)).hash(hasher),
            Block::Route(stops) => stops.len().hash(hasher),
            Block::Tiles(tiles) => tiles.len().hash(hasher),
            Block::Item(item, blocks) => {
                (
                    item.lead.is_some(),
                    item.trail.len(),
                    item.title_size.map(f32::to_bits),
                    item.min_height.map(f32::to_bits),
                )
                    .hash(hasher);
                if let Some(lead) = &item.lead {
                    (lead.size.map(f32::to_bits), lead.top).hash(hasher);
                }
                (item.overline.is_some(), item.note.is_empty()).hash(hasher);
                if item.wrap {
                    (&item.title, &item.note).hash(hasher);
                }
                for block in blocks {
                    block.hash_shape(hasher);
                }
            }
            Block::Frame(view, blocks) => {
                view.min_height.map(f32::to_bits).hash(hasher);
                for block in blocks {
                    block.hash_shape(hasher);
                }
            }
            Block::Row(gap, blocks) => {
                gap.to_bits().hash(hasher);
                for block in blocks {
                    block.hash_shape(hasher);
                }
            }
            Block::Divided(blocks) => {
                for block in blocks {
                    block.hash_shape(hasher);
                }
            }
            Block::Scrolled(_, height, _) => height.to_bits().hash(hasher),
            Block::Pages(pages) => {
                pages.shown.hash(hasher);
                for block in pages.pages.get(pages.shown).into_iter().flatten() {
                    block.hash_shape(hasher);
                }
            }
            Block::Rows(blocks) | Block::Staggered { blocks, .. } => {
                for block in blocks {
                    block.hash_shape(hasher);
                }
            }
            // Which column each card goes in follows from which cards there are, in order.
            Block::Columns(Split::Balanced { level }, blocks) => {
                level.hash(hasher);
                for (index, block) in blocks.iter().enumerate() {
                    block.balanced_key(index).hash(hasher);
                    block.hash_shape(hasher);
                }
            }
            Block::Grid(columns, gaps, blocks) => {
                (columns, gaps.map(f32::to_bits)).hash(hasher);
                for block in blocks {
                    block.hash_shape(hasher);
                }
            }
            Block::Columns(Split::Lead { width, height }, blocks) => {
                (width.to_bits(), height.to_bits()).hash(hasher);
                for block in blocks {
                    block.hash_shape(hasher);
                }
            }
            Block::Columns(Split::Trail { width }, blocks) => {
                width.to_bits().hash(hasher);
                for block in blocks {
                    block.hash_shape(hasher);
                }
            }
            Block::Board(columns) => {
                for column in columns {
                    column
                        .iter()
                        .map(|tile| tile.span)
                        .collect::<Vec<_>>()
                        .hash(hasher);
                }
            }
            Block::Buttons(row) => (row.buttons.len(), row.compact).hash(hasher),
            Block::Actions(tiles) => tiles.len().hash(hasher),
            // Which rows the cards stand in, how many lines each name and the caption take.
            Block::Gallery(view) => {
                (
                    view.places,
                    view.caption_lines,
                    view.cards.is_empty(),
                    view.keys.len(),
                )
                    .hash(hasher);
                for card in &view.cards {
                    (card.slot, card.lines).hash(hasher);
                }
            }
            Block::Search(view) => (ROWS, view.preview.is_some()).hash(hasher),
            Block::Code(code) => {
                (code.heading.is_some(), code.wrap, code.lines.len()).hash(hasher);
                if code.wrap {
                    for line in &code.lines {
                        line.text.hash(hasher);
                    }
                }
            }
            Block::Hero(hero) => (hero.lead.is_some(), hero.heading, hero.lines.len()).hash(hasher),
            Block::Timeline(view) => {
                (view.side.is_some(), view.lanes.len(), !view.pins.is_empty()).hash(hasher)
            }
            Block::Ledger(ledger) => {
                let overflows = ledger.overflows();
                (ledger.columns.is_some(), overflows).hash(hasher);
                if !overflows {
                    ledger.entries.len().hash(hasher);
                    for entry in &ledger.entries {
                        (entry.bars.len(), entry.folded.is_some()).hash(hasher);
                    }
                }
            }
            Block::Table(table) => (table.columns.len(), table.rows.len()).hash(hasher),
            // It floats over the panel, so it never decides its size.
            Block::Prompt(_) => {}
            Block::Views(views) => (
                views.tabs.len(),
                views.buttons.len(),
                views.icons.iter().map(Vec::len).collect::<Vec<_>>(),
                views.picks.len(),
                views.lead.is_some(),
            )
                .hash(hasher),
            // Text that wraps decides the height, so the panel grows as it is typed or arrives.
            Block::Input(view) => view.text.hash(hasher),
            Block::Transcript(transcript) => {
                for turn in &transcript.turns {
                    match turn {
                        Turn::Mine { text, actions, .. } => {
                            text.text.len().hash(hasher);
                            actions.len().hash(hasher);
                        }
                        Turn::Theirs {
                            detail,
                            pieces,
                            streaming,
                            actions,
                            sources,
                            ..
                        } => {
                            (streaming, actions.len(), sources.len(), detail.is_some())
                                .hash(hasher);
                            let words = |text: &str, hasher: &mut DefaultHasher| {
                                if *streaming {
                                    text.hash(hasher);
                                } else {
                                    text.len().hash(hasher);
                                }
                            };
                            if let Some(detail) = detail {
                                for (part, _) in &detail.parts {
                                    words(part, hasher);
                                }
                            }
                            for piece in pieces {
                                match piece {
                                    Piece::Text(text) | Piece::Quote(text) => {
                                        words(&text.text, hasher);
                                    }
                                    Piece::List(entries) => {
                                        for entry in entries {
                                            (entry.depth, entry.number).hash(hasher);
                                            words(&entry.text.text, hasher);
                                        }
                                    }
                                    Piece::Table(table) => {
                                        table.rows.len().hash(hasher);
                                        for row in &table.rows {
                                            if let TableRow::Line(line) = row {
                                                for cell in &line.cells {
                                                    if let TableCell::Text { text, .. } = cell {
                                                        words(text, hasher);
                                                    }
                                                }
                                            }
                                        }
                                    }
                                    Piece::Code(code) => code.lines.len().hash(hasher),
                                    Piece::Pairs(pairs) => {
                                        for (name, value, _) in pairs {
                                            (name, value).hash(hasher);
                                        }
                                    }
                                    Piece::Blocks(blocks) => {
                                        for block in blocks {
                                            block.hash_shape(hasher);
                                        }
                                    }
                                }
                            }
                        }
                        Turn::Waiting { .. } => 0u8.hash(hasher),
                    }
                }
            }
            // Folding changes its height, so the panel is measured again as it folds.
            Block::Player(view) => (
                view.stopped.len(),
                (view.fold.clamp(0.0, 1.0) * 64.0).round() as u8,
            )
                .hash(hasher),
            Block::Card(title, size, blocks) => {
                (title.is_some(), size).hash(hasher);
                for block in blocks {
                    block.hash_shape(hasher);
                }
            }
            Block::Switches(tiles) => tiles.len().hash(hasher),
            // They wrap, so what they say decides how many lines they take.
            Block::Warnings(warnings) => {
                for warning in warnings {
                    (&warning.label, &warning.value).hash(hasher);
                }
            }
            Block::Meters(columns, meters) => {
                (columns, meters.len()).hash(hasher);
                for meter in meters {
                    (discriminant(&meter.shape), meter.on_click.is_some()).hash(hasher);
                    if let MeterShape::History { history, .. } = &meter.shape {
                        history.is_some().hash(hasher);
                    }
                }
            }
            Block::Chart(view) => view.height.to_bits().hash(hasher),
            // Its words wrap, so they decide how many lines it takes.
            Block::Empty(view) => (
                view.height.map(f32::to_bits),
                view.min_width.map(f32::to_bits),
                &view.text,
                view.action.is_some(),
                view.glyph.is_some(),
            )
                .hash(hasher),
        }
    }
}

impl PanelView {
    pub fn key(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        discriminant(&self.header).hash(&mut hasher);
        self.scroll.hash(&mut hasher);
        match &self.header {
            Header::Path(path) => path.hash(&mut hasher),
            Header::Views(views) => {
                views.tabs.len().hash(&mut hasher);
                views.buttons.len().hash(&mut hasher);
            }
            Header::Tabs | Header::None => {}
        }
        for block in &self.blocks {
            block.hash_shape(&mut hasher);
        }
        hasher.finish()
    }
}

const GRID_GAP: f32 = 10.0;

/// How far past what a scrolling [`Block::Placed`] shows its blocks are still drawn, so ones
/// scrolling in are ready.
pub const PLACED_MARGIN: f32 = 240.0;

#[cfg(test)]
#[path = "model_test.rs"]
mod tests;
