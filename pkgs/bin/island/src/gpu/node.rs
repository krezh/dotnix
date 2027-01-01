//! A small flexbox tree, laid out with taffy and painted into sprites. Panels are built from it.

use std::{
    borrow::Cow,
    collections::{HashMap, hash_map::DefaultHasher},
    hash::{Hash, Hasher},
    ops::Range,
    path::PathBuf,
    rc::Rc,
    time::Duration,
};

use taffy::{
    AlignItems, AvailableSpace, CompactLength, Dimension, Display, FlexDirection, FlexWrap,
    JustifyContent, LengthPercentage, LengthPercentageAuto, MinTrackSizingFunction, NodeId,
    Position, Rect, Size, Style, TaffyTree, compute_leaf_layout,
    style_helpers::{fr, minmax, repeat},
};

use super::{
    depth::Depth,
    glass::Tone,
    paint::{Fit, Framing, Painter},
    panel::{
        Beamed, Built, Chart, Countdown, Ease, Easing, Hit, Marquee, MorphText, Pulse, PulseKind,
        Reveal, Rise, Scrolling, Shown, Sliding, noted,
    },
    renderer::{Covers, Gpu, Sprite, overlap},
    widget::tinted,
    wrap::cut_styles,
};
use crate::{
    components::{
        chart::{Phase, Series},
        popover::SHADOW_SPREAD,
        search::RowScroll as Rows,
        slider::OnChange,
        text::Style as TextStyle,
    },
    drawing::Drawing,
    math::color as solid,
    panel::{Handler, Point, SharedString},
    picture::Picture,
    spring::SpringConfig,
    stage::CONTENT_IN,
    theme::{
        ACCENT, CARD_SHADOW_ALPHA, CARD_SHADOW_DROP, CARD_SHADOW_SIGMA, CARD_UNDER_ALPHA,
        CONTROL_ALPHA, CRUST, FONT, MONO, RAISED_SHADOW_ALPHA, RAISED_SHADOW_DROP,
        RAISED_SHADOW_SIGMA, RAISED_UNDER_ALPHA, SHADOW_ALPHA, SURFACE1, TEXT, TINT,
    },
    tooltip::Tooltip,
    ui::TEXT_SIZE,
};

pub const MEDIUM: u16 = 500;
pub const SEMIBOLD: u16 = 600;
/// Past any child's index, so a node's eases are named apart from its children.
const EASES: usize = 1 << 20;
pub(super) const EDGE_RAMP: f32 = 24.0;
/// How soft a [`Node::glows`] light is, and how far below it it falls.
const GLOW_SIGMA: f32 = 12.0;
const GLOW_DROP: f32 = 8.0;
const STRIPE_W: f32 = 1.9;
const STRIPE_EVERY: f32 = 5.5;
const DASH: f32 = 2.5;
const DASH_EVERY: f32 = 5.5;
pub const BOLD: u16 = 700;
/// The line height when nothing sets one.
pub const LEADING: f32 = 1.618;

#[derive(Clone, Copy, Default)]
struct Inherited {
    size: Option<f32>,
    weight: Option<u16>,
    color: Option<u32>,
    leading: Option<f32>,
    /// A line height in pixels, over `leading`.
    line: Option<f32>,
    nowrap: Option<bool>,
    ellipsis: Option<bool>,
    mono: Option<bool>,
    strike: Option<bool>,
    centred: Option<bool>,
}

#[derive(Clone, Copy, PartialEq)]
struct Words {
    size: f32,
    weight: u16,
    color: u32,
    leading: f32,
    /// A line height in pixels, over `leading`.
    fixed: Option<f32>,
    nowrap: bool,
    ellipsis: bool,
    mono: bool,
    strike: bool,
    /// Each wrapped line centred in the width, rather than starting at its left.
    centred: bool,
    /// Lines come out on whole pixels of the screen.
    scale: f32,
}

impl Words {
    fn base(scale: f32) -> Self {
        Self {
            scale,
            size: TEXT_SIZE,
            weight: MEDIUM,
            color: TEXT,
            leading: LEADING,
            fixed: None,
            nowrap: false,
            ellipsis: false,
            mono: false,
            strike: false,
            centred: false,
        }
    }

    fn family(self) -> &'static str {
        if self.mono { MONO } else { FONT }
    }

    fn fit(self, room: Option<f32>, most: Option<usize>) -> Fit {
        Fit {
            room,
            wraps: !self.nowrap,
            ellipsis: self.ellipsis,
            most,
        }
    }

    fn line(self) -> f32 {
        snap(self.fixed.unwrap_or(self.size * self.leading), self.scale)
    }

    fn with(self, own: Inherited) -> Self {
        Self {
            scale: self.scale,
            size: own.size.unwrap_or(self.size),
            weight: own.weight.unwrap_or(self.weight),
            color: own.color.unwrap_or(self.color),
            leading: own.leading.unwrap_or(self.leading),
            fixed: own.line.or(if own.leading.is_some() {
                None
            } else {
                self.fixed
            }),
            nowrap: own.nowrap.unwrap_or(self.nowrap),
            ellipsis: own.ellipsis.unwrap_or(self.ellipsis),
            mono: own.mono.unwrap_or(self.mono),
            strike: own.strike.unwrap_or(self.strike),
            centred: own.centred.unwrap_or(self.centred),
        }
    }
}

enum Content {
    None,
    Text {
        text: SharedString,
        lines: Option<usize>,
        moves: bool,
    },
    Glyph(PathBuf, u32),
    Picture(Picture, Framing),
    Drawing(String, Drawing),
    Chart(Vec<Series>, Option<Phase>),
    Countdown(Box<Countdown>),
    Sprites(Vec<Sprite>),
    Marquee {
        text: SharedString,
        slot: Option<f32>,
        on_hover: bool,
    },
    Caret,
    Pulse(PulseKind, [f32; 4], f32),
    Stripes([f32; 4]),
    Gridlines(usize, [f32; 4]),
    Styled {
        text: SharedString,
        styles: Vec<(Range<usize>, TextStyle)>,
        links: Vec<(Range<usize>, String)>,
        lines: Option<usize>,
    },
}

/// Answers the pointer in a panel.
#[derive(Default)]
struct Answers {
    on_click: Option<Handler>,
    on_right: Option<Handler>,
    hover: Option<f32>,
    typing: bool,
    tip: Option<Tooltip>,
    on_change: Option<OnChange>,
    on_hover: Option<Handler>,
    on_point: Option<Point>,
    on_rows: Option<Rows>,
    anchor: Option<SharedString>,
    immediate: bool,
    blocks: bool,
    lit: Option<u32>,
    shown_in: Option<SharedString>,
    pulsing: bool,
}

pub struct Node {
    style: Style,
    words: Inherited,
    fill: Option<([f32; 4], f32)>,
    /// How much the fill fades down it: 0 for flat.
    fill_fade: f32,
    /// Turned this far about each of its parts' middles, in radians, such as a card dealt in.
    turn: f32,
    /// A soft light of a color under it, with corners this round, such as a cover's own color.
    glow: Option<([f32; 4], f32)>,
    wash: Option<([f32; 4], f32)>,
    covers: Covers,
    ring: Option<([f32; 4], f32)>,
    top_line: Option<[f32; 4]>,
    depth: Option<(Depth, f32)>,
    opacity: f32,
    clip: bool,
    /// How far past its sides it shows what it clips.
    aside: f32,
    spill: f32,
    redraws_after: f32,
    content: Content,
    name: Option<u64>,
    children: Vec<Node>,
    answers: Answers,
    scroll: Option<SharedString>,
    rounding: f32,
    /// What scrolls fades out under its top and bottom.
    soft: bool,
    /// The most out of view its soft edges show for, however far it can scroll now.
    soft_reach: f32,
    /// The furthest it scrolls, however much it holds.
    scroll_reach: f32,
    /// Scrolled this far by its owner rather than by the wheel.
    scroll_at: Option<f32>,
    /// Opens scrolled to its end, and stays there as more arrives until scrolled away from it.
    follows: bool,
    eases: Vec<(Easing, f32, SpringConfig)>,
    /// Takes up room but shows nothing.
    hidden: bool,
    /// Casts a shadow with corners this round.
    shadow: Option<f32>,
    /// Comes into view, or with `true`, goes.
    rises: bool,
    /// How long coming into view waits before it starts.
    rise_delay: Duration,
    /// Runs a beam round itself while this is true.
    busy: Option<bool>,
    /// How round the corners the beam turns are.
    beam_radius: f32,
    /// The hover on what it holds slides from one to the next, as along a list.
    glides: bool,
    joins: bool,
    inert: bool,
    /// Lit glass under it with corners this round in a tone, showing always, as a list's chosen
    /// row or a picked tab does.
    glass: Option<(f32, Tone)>,
    /// A card with corners this round: dark glass over the panel, casting an even shadow.
    card: Option<f32>,
    /// A control at rest with corners this round: glass raised off what it sits on, lit in a
    /// colour of its own or not.
    raised: Option<(f32, Option<u32>)>,
    /// Gray glass under it with corners this round, still.
    chosen: Option<f32>,
}

/// What a control rests on: a fill, or glass raised off what it sits on, plain or lit in a colour.
#[derive(Clone, Copy)]
pub enum Rest {
    Fill([f32; 4]),
    Raised,
    Lit(u32),
}

impl From<[f32; 4]> for Rest {
    fn from(fill: [f32; 4]) -> Self {
        Self::Fill(fill)
    }
}

pub fn div() -> Node {
    Node {
        style: Style {
            display: Display::Flex,
            flex_direction: FlexDirection::Column,
            position: Position::Relative,
            ..Style::default()
        },
        words: Inherited::default(),
        fill: None,
        fill_fade: 0.0,
        turn: 0.0,
        glow: None,
        wash: None,
        covers: Covers::NONE,
        ring: None,
        top_line: None,
        depth: None,
        opacity: 1.0,
        clip: false,
        aside: 0.0,
        spill: 0.0,
        redraws_after: f32::INFINITY,
        content: Content::None,
        name: None,
        children: Vec::new(),
        answers: Answers::default(),
        scroll: None,
        rounding: 0.0,
        soft: false,
        soft_reach: f32::INFINITY,
        scroll_reach: f32::INFINITY,
        scroll_at: None,
        follows: false,
        eases: Vec::new(),
        hidden: false,
        shadow: None,
        rises: false,
        rise_delay: Duration::ZERO,
        busy: None,
        beam_radius: crate::ui::CONTROL_RADIUS,
        glides: false,
        joins: false,
        inert: false,
        glass: None,
        card: None,
        raised: None,
        chosen: None,
    }
}

pub fn text(text: impl Into<SharedString>) -> Node {
    let mut node = div();
    node.content = Content::Text {
        text: text.into(),
        lines: None,
        moves: false,
    };
    node
}

/// Words that morph into what they say next.
pub fn moving(words: impl Into<SharedString>) -> Node {
    let mut node = text(words);
    if let Content::Text { moves, .. } = &mut node.content {
        *moves = true;
    }
    node
}

/// Held to `lines`, the last ending in an ellipsis.
pub fn clamped(words: impl Into<SharedString>, lines: usize) -> Node {
    let mut node = text(words);
    if let Content::Text { lines: most, .. } = &mut node.content {
        *most = Some(lines);
    }
    node
}

pub fn glyph(path: impl Into<PathBuf>, side: f32, tint: u32) -> Node {
    let mut node = div().size(side).flex_none();
    node.content = Content::Glyph(path.into(), tint);
    node
}

pub fn picture(picture: Picture, side: f32) -> Node {
    let mut node = div().size(side).flex_none();
    node.content = Content::Picture(picture, Framing::Contain);
    node
}

/// Own drawing in a square, in the part of the atlas named `key`.
pub fn drawing(key: impl Into<String>, drawing: Drawing) -> Node {
    let mut node = div().size(drawing.side).flex_none();
    node.content = Content::Drawing(key.into(), drawing);
    node
}

/// Fills what it is given.
pub fn chart(series: Vec<Series>, phase: Option<Phase>) -> Node {
    let mut node = div();
    node.content = Content::Chart(series, phase);
    node
}

pub fn countdown(countdown: Countdown) -> Node {
    let mut node = div().absolute().inset(0.0);
    node.content = Content::Countdown(Box::new(countdown));
    node
}

/// As wide as it is given, centred if it fits and otherwise gliding while the pointer is on what
/// holds it.
pub fn marquee_on_hover(words: impl Into<SharedString>) -> Node {
    let mut node = div();
    node.content = Content::Marquee {
        text: words.into(),
        slot: None,
        on_hover: true,
    };
    node
}

/// Text in ranges of styles, its links clickable.
pub fn styled(
    words: impl Into<SharedString>,
    styles: Vec<(Range<usize>, TextStyle)>,
    links: Vec<(Range<usize>, String)>,
    lines: Option<usize>,
) -> Node {
    let mut node = div();
    node.content = Content::Styled {
        text: words.into(),
        styles,
        links,
        lines,
    };
    node
}

/// `words`, centred in the width of the widest of `fits`, so what it sits in never resizes as it
/// changes.
pub fn steady(words: impl Into<SharedString>, fits: Vec<SharedString>) -> Node {
    div()
        .flex_none()
        .items_center()
        .nowrap()
        .children(fits.into_iter().map(|fit| {
            let mut unseen = text(fit).h(0.0);
            unseen.hidden = true;
            unseen
        }))
        .child(moving(words))
}

/// A shape following the clock.
pub fn pulse(kind: PulseKind, tint: [f32; 4], radius: f32) -> Node {
    let mut node = div();
    node.content = Content::Pulse(kind, tint, radius);
    node
}

/// Diagonal hatching over all of it.
pub fn stripes(tint: [f32; 4]) -> Node {
    let mut node = div();
    node.content = Content::Stripes(tint);
    node
}

/// `count` dashed lines down it, spread evenly.
pub fn gridlines(count: usize, tint: [f32; 4]) -> Node {
    let mut node = div();
    node.content = Content::Gridlines(count, tint);
    node
}

/// Where typing goes, breathing rather than blinking.
pub fn caret(height: f32) -> Node {
    let mut node = div().w(2.0).h(height).flex_none();
    node.content = Content::Caret;
    node
}

/// Sprites of its own, relative to its corner.
pub fn sprites(sprites: Vec<Sprite>) -> Node {
    let mut node = div();
    node.content = Content::Sprites(sprites);
    node
}

fn length(value: f32) -> LengthPercentageAuto {
    LengthPercentageAuto::length(value)
}

impl Node {
    pub fn flex(mut self) -> Self {
        self.style.flex_direction = FlexDirection::Row;
        self
    }

    pub fn col(mut self) -> Self {
        self.style.flex_direction = FlexDirection::Column;
        self
    }

    pub fn wrap(mut self) -> Self {
        self.style.flex_direction = FlexDirection::Row;
        self.style.flex_wrap = FlexWrap::Wrap;
        self
    }

    pub fn gap(mut self, gap: f32) -> Self {
        self.style.gap = Size {
            width: LengthPercentage::length(gap),
            height: LengthPercentage::length(gap),
        };
        self
    }

    pub fn gap_y(mut self, gap: f32) -> Self {
        self.style.gap.height = LengthPercentage::length(gap);
        self
    }

    pub fn items_center(mut self) -> Self {
        self.style.align_items = AlignItems::CENTER;
        self
    }

    pub fn items_start(mut self) -> Self {
        self.style.align_items = AlignItems::FLEX_START;
        self
    }

    pub fn items_end(mut self) -> Self {
        self.style.align_items = AlignItems::END;
        self
    }

    pub fn items_baseline(mut self) -> Self {
        self.style.align_items = AlignItems::BASELINE;
        self
    }

    pub fn justify_center(mut self) -> Self {
        self.style.justify_content = JustifyContent::CENTER;
        self
    }

    pub fn justify_between(mut self) -> Self {
        self.style.justify_content = JustifyContent::SPACE_BETWEEN;
        self
    }

    pub fn justify_end(mut self) -> Self {
        self.style.justify_content = JustifyContent::FLEX_END;
        self
    }

    pub fn justify_start(mut self) -> Self {
        self.style.justify_content = JustifyContent::FLEX_START;
        self
    }

    /// Its children in `columns` equal columns, filled a row at a time: shared out when its width
    /// is set, and otherwise each as wide as the widest child.
    pub fn grid(mut self, columns: usize) -> Self {
        let columns = u16::try_from(columns.max(1)).unwrap_or(u16::MAX);
        self.style.display = Display::Grid;
        self.style.grid_template_columns = vec![repeat(
            columns,
            vec![minmax(MinTrackSizingFunction::length(0.0), fr(1.0))],
        )];
        self.style.align_items = AlignItems::START;
        self
    }

    pub fn flex_1(mut self) -> Self {
        self.style.flex_grow = 1.0;
        self.style.flex_shrink = 1.0;
        self.style.flex_basis = Dimension::percent(0.0);
        self
    }

    pub fn flex_none(mut self) -> Self {
        self.style.flex_grow = 0.0;
        self.style.flex_shrink = 0.0;
        self
    }

    pub fn grow(mut self, by: f32) -> Self {
        self.style.flex_grow = by;
        self
    }

    pub fn w(mut self, width: f32) -> Self {
        self.style.size.width = Dimension::length(width);
        self
    }

    pub fn h(mut self, height: f32) -> Self {
        self.style.size.height = Dimension::length(height);
        self
    }

    pub fn size(self, side: f32) -> Self {
        self.w(side).h(side)
    }

    pub fn w_full(mut self) -> Self {
        self.style.size.width = Dimension::percent(1.0);
        self
    }

    pub fn h_full(mut self) -> Self {
        self.style.size.height = Dimension::percent(1.0);
        self
    }

    pub fn w_share(mut self, share: f32) -> Self {
        self.style.size.width = Dimension::percent(share);
        self
    }

    pub fn size_full(self) -> Self {
        self.w_full().h_full()
    }

    pub fn min_w(mut self, width: f32) -> Self {
        self.style.min_size.width = length(width);
        self
    }

    pub fn min_h(mut self, height: f32) -> Self {
        self.style.min_size.height = length(height);
        self
    }

    pub fn max_w(mut self, width: f32) -> Self {
        self.style.max_size.width = length(width);
        self
    }

    pub fn max_h(mut self, height: f32) -> Self {
        self.style.max_size.height = length(height);
        self
    }

    pub fn p(self, all: f32) -> Self {
        self.px(all).py(all)
    }

    pub fn px(self, side: f32) -> Self {
        self.pl(side).pr(side)
    }

    pub fn py(self, side: f32) -> Self {
        self.pt(side).pb(side)
    }

    pub fn pl(mut self, side: f32) -> Self {
        self.style.padding.left = LengthPercentage::length(side);
        self
    }

    pub fn pr(mut self, side: f32) -> Self {
        self.style.padding.right = LengthPercentage::length(side);
        self
    }

    pub fn pt(mut self, side: f32) -> Self {
        self.style.padding.top = LengthPercentage::length(side);
        self
    }

    pub fn pb(mut self, side: f32) -> Self {
        self.style.padding.bottom = LengthPercentage::length(side);
        self
    }

    pub fn ml(mut self, side: f32) -> Self {
        self.style.margin.left = length(side);
        self
    }

    /// Takes all the room left before it, pushing it to its line's end.
    pub fn ml_auto(mut self) -> Self {
        self.style.margin.left = LengthPercentageAuto::auto();
        self
    }

    pub fn mr(mut self, side: f32) -> Self {
        self.style.margin.right = length(side);
        self
    }

    pub fn mx(self, side: f32) -> Self {
        self.ml(side).mr(side)
    }

    pub fn mt(mut self, side: f32) -> Self {
        self.style.margin.top = length(side);
        self
    }

    pub fn absolute(mut self) -> Self {
        self.style.position = Position::Absolute;
        self
    }

    pub fn inset(mut self, all: f32) -> Self {
        self.style.inset = Rect {
            left: length(all),
            right: length(all),
            top: length(all),
            bottom: length(all),
        };
        self
    }

    pub fn left(mut self, at: f32) -> Self {
        self.style.inset.left = length(at);
        self
    }

    pub fn right(mut self, at: f32) -> Self {
        self.style.inset.right = length(at);
        self
    }

    pub fn top(mut self, at: f32) -> Self {
        self.style.inset.top = length(at);
        self
    }

    pub fn bottom(mut self, at: f32) -> Self {
        self.style.inset.bottom = length(at);
        self
    }

    pub fn text_size(mut self, size: f32) -> Self {
        self.words.size = Some(size);
        self
    }

    pub fn weight(mut self, weight: u16) -> Self {
        self.words.weight = Some(weight);
        self
    }

    pub fn color(mut self, color: u32) -> Self {
        self.words.color = Some(color);
        self
    }

    pub fn leading(mut self, leading: f32) -> Self {
        self.words.leading = Some(leading);
        self
    }

    pub fn line(mut self, height: f32) -> Self {
        self.words.line = Some(height);
        self
    }

    pub fn mono(mut self) -> Self {
        self.words.mono = Some(true);
        self
    }

    /// Each line of its wrapped words centred, such as a sentence under a centred title.
    pub fn centred_lines(mut self) -> Self {
        self.words.centred = Some(true);
        self
    }

    pub fn mb(mut self, value: f32) -> Self {
        self.style.margin.bottom = LengthPercentageAuto::length(value);
        self
    }

    /// As wide as what holds it without widening it, so what is in it wraps instead.
    pub fn yields(mut self) -> Self {
        self.style.size.width = Dimension::length(0.0);
        self.style.min_size.width = LengthPercentageAuto::percent(1.0);
        self
    }

    pub fn max_w_share(mut self, share: f32) -> Self {
        self.style.max_size.width = LengthPercentageAuto::percent(share);
        self
    }

    /// Takes up its room but shows nothing.
    pub fn unseen(mut self) -> Self {
        self.hidden = true;
        self
    }

    pub fn nowrap(mut self) -> Self {
        self.words.nowrap = Some(true);
        self
    }

    /// Known by `id` wherever it sits, so what it holds keeps its text and motion as it moves.
    pub fn named(mut self, id: &str) -> Self {
        let mut hasher = DefaultHasher::new();
        id.hash(&mut hasher);
        self.name = Some(hasher.finish());
        self
    }

    /// A picture filling its box, what spills over cut off.
    pub fn cover(mut self) -> Self {
        if let Content::Picture(_, framing) = &mut self.content {
            *framing = Framing::Cover;
        }
        self
    }

    /// On one line, ending in an ellipsis if it does not fit.
    pub fn truncate(mut self) -> Self {
        self.words.nowrap = Some(true);
        self.words.ellipsis = Some(true);
        self.clip = true;
        self
    }

    pub fn bg(mut self, color: [f32; 4], radius: f32) -> Self {
        self.fill = Some((color, radius));
        self
    }

    /// It and what it holds turned `radians` about their middles, such as a picture dealt in at
    /// a slant. Meant for something whose parts share its middle, such as a picture and its
    /// shadow.
    pub fn turned(mut self, radians: f32) -> Self {
        self.turn = radians;
        self
    }

    /// Its fill fading down it, to `1 - by` of its color at its foot.
    pub fn fades_down(mut self, by: f32) -> Self {
        self.fill_fade = by;
        self
    }

    /// A soft light of `color` spreading from under it, as a shadow does, such as a cover's own
    /// color glowing round it.
    pub fn glows(mut self, color: [f32; 4], radius: f32) -> Self {
        self.glow = Some((color, radius));
        self
    }

    /// A soft light of `color` from its top left corner, within its own corners.
    /// Hidden where `covers`, placed from its top left, lie over it.
    pub fn under(mut self, covers: Covers) -> Self {
        self.covers = covers;
        self
    }

    pub fn wash(mut self, color: [f32; 4], radius: f32) -> Self {
        self.wash = Some((color, radius));
        self
    }

    pub fn outline(mut self, color: [f32; 4], radius: f32) -> Self {
        self.ring = Some((color, radius));
        self
    }

    /// Sunk into what it sits on or standing up from it, with corners this round.
    pub fn depth(mut self, depth: Depth, radius: f32) -> Self {
        self.depth = Some((depth, radius));
        self
    }

    /// A one-pixel rule along its top.
    pub fn rule(mut self, color: [f32; 4]) -> Self {
        self.top_line = Some(color);
        self.style.border.top = LengthPercentage::length(1.0);
        self
    }

    pub fn opacity(mut self, opacity: f32) -> Self {
        self.opacity = opacity;
        self
    }

    pub fn clip(mut self) -> Self {
        self.clip = true;
        self
    }

    /// Casts a soft shadow round it, as what floats over a panel does.
    pub fn casts(mut self, radius: f32) -> Self {
        self.shadow = Some(radius);
        self
    }

    /// A beam runs round it while `busy`.
    pub fn beams(mut self, busy: bool) -> Self {
        self.busy = Some(busy);
        self
    }

    /// As [`Node::beams`], round corners of `radius` rather than a control's.
    pub fn beams_round(mut self, busy: bool, radius: f32) -> Self {
        self.busy = Some(busy);
        self.beam_radius = radius;
        self
    }

    /// Fades in and settles into place the first time it is drawn.
    pub fn rises(mut self) -> Self {
        self.rises = true;
        self
    }

    /// As [`Node::rises`], once `delay` has passed, such as one of several rising in turn.
    pub fn rises_after(mut self, delay: Duration) -> Self {
        self.rises = true;
        self.rise_delay = delay;
        self
    }

    /// This share of what holds it, easing there when the share changes.
    pub fn springy(self, share: f32) -> Self {
        self.springy_with(share, CONTENT_IN)
    }

    pub fn springy_with(self, share: f32, config: SpringConfig) -> Self {
        self.w_share(share)
            .eases(Easing::Wide { whole: 0.0 }, share, config)
    }

    /// Eases to `value` when it changes, starting there.
    pub fn eases(mut self, easing: Easing, value: f32, config: SpringConfig) -> Self {
        self.eases.push((easing, value, config));
        self
    }

    /// What scrolls under its top and bottom fades away, more the more lies past each.
    pub fn soft_edges(mut self) -> Self {
        self.soft = true;
        self
    }

    /// As [`Self::soft_edges`], showing for no more than `reach` out of view.
    pub fn soft_within(mut self, reach: f32) -> Self {
        self.soft_reach = reach;
        self
    }

    /// Scrolls no further than `reach`.
    pub fn scrolls_within(mut self, reach: f32) -> Self {
        self.scroll_reach = reach;
        self
    }

    pub fn scrolls(mut self, key: impl Into<SharedString>) -> Self {
        self.scroll = Some(key.into());
        self.clip = true;
        self
    }

    /// What it clips still shows this far past its sides, such as rows sliding off.
    pub fn shows_aside(mut self, by: f32) -> Self {
        self.aside = by;
        self
    }

    /// What it scrolls is drawn this far past its edges, such as the shadows of its cards, though
    /// past its top and bottom only while nothing more lies that way.
    pub fn spills(mut self, by: f32) -> Self {
        self.spill = by;
        self
    }

    /// Holds only what is near what shows, so once scrolled this far it is laid out again.
    pub fn redraws_after(mut self, by: f32) -> Self {
        self.redraws_after = by;
        self
    }

    /// Scrolled `offset` down by its owner, such as to keep what is picked in view; the wheel
    /// leaves it to the owner, and what is past its edges fades as it does for [`Self::scrolls`].
    pub fn scrolled_to(mut self, key: impl Into<SharedString>, offset: f32) -> Self {
        self.scroll = Some(key.into());
        self.clip = true;
        self.scroll_at = Some(offset);
        self
    }

    /// As it scrolls, keeps its end in view while more arrives, until scrolled away from it.
    pub fn follows_end(mut self) -> Self {
        self.follows = true;
        self
    }

    pub fn child(mut self, child: Node) -> Self {
        self.children.push(child);
        self
    }

    pub fn children(mut self, children: impl IntoIterator<Item = Node>) -> Self {
        self.children.extend(children);
        self
    }

    pub fn when(self, condition: bool, then: impl FnOnce(Self) -> Self) -> Self {
        if condition { then(self) } else { self }
    }

    pub fn when_some<T>(self, value: Option<T>, then: impl FnOnce(Self, T) -> Self) -> Self {
        match value {
            Some(value) => then(self, value),
            None => self,
        }
    }

    pub fn no_shrink(mut self) -> Self {
        self.style.flex_shrink = 0.0;
        self
    }

    pub fn left_share(mut self, share: f32) -> Self {
        self.style.inset.left = LengthPercentageAuto::percent(share);
        self
    }

    /// A picture's corners.
    pub fn rounded(mut self, radius: f32) -> Self {
        self.rounding = radius;
        self
    }

    pub fn on_click(mut self, handler: Handler) -> Self {
        self.answers.on_click = Some(handler);
        self
    }

    pub fn on_right(mut self, handler: Handler) -> Self {
        self.answers.on_right = Some(handler);
        self
    }

    /// Tinted, at this radius, while the pointer is on it.
    /// Words in the color it hands down turn to `tint` under the pointer.
    pub fn lit(mut self, tint: u32) -> Self {
        self.answers.lit = Some(tint);
        self
    }

    /// Unseen until the pointer is in the rect anchored as `group`.
    /// Fades in and out for as long as it shows.
    pub fn pulsing(mut self) -> Self {
        self.answers.pulsing = true;
        self
    }

    pub fn shown_in(mut self, group: SharedString) -> Self {
        self.answers.shown_in = Some(group);
        self
    }

    /// Shows no hover.
    pub fn unlit(mut self) -> Self {
        self.answers.hover = None;
        self
    }

    pub fn hover(mut self, radius: f32) -> Self {
        self.answers.hover = Some(radius);
        self
    }

    /// A field to type in, with corners `radius` round: hovers as everything does, under the text
    /// cursor.
    pub fn types(mut self, radius: f32) -> Self {
        self.answers.typing = true;
        self.hover(radius)
    }

    /// The hover on what it holds slides from one to the next, as along a list, rather than coming
    /// up on each where it is. What hovers deeper inside them hovers where it is.
    pub fn glides(mut self) -> Self {
        self.glides = true;
        self
    }

    /// The pointer goes through it and everything it holds, such as a view on its way out.
    pub fn inert(mut self) -> Self {
        self.inert = true;
        self
    }

    /// A row of a list that lights by one of its own layers, rather than itself, still has the
    /// hover slide to it along the list.
    pub fn joins(mut self) -> Self {
        self.joins = true;
        self
    }

    /// Lit glass under it with corners `radius` round, as the hover is, showing always: what is
    /// chosen in a list the pointer and the keys both move through.
    pub fn glass(mut self, radius: f32) -> Self {
        self.glass = Some((radius, Tone::Pointer));
        self
    }

    /// Gray glass under it with corners `radius` round, showing always: the picked tab of a strip.
    pub fn chosen_glass(mut self, radius: f32) -> Self {
        self.glass = Some((radius, Tone::Chosen));
        self
    }

    /// Draws it as a card with corners `radius` round: glass on a darker fill, lifted off the panel
    /// by an even shadow.
    pub fn card(mut self, radius: f32) -> Self {
        self.card = Some(radius);
        self
    }

    /// Gray glass under it with corners `radius` round, lit evenly, where it stays put: the chosen
    /// row of a list that opens over the panel.
    pub fn chosen(mut self, radius: f32) -> Self {
        self.chosen = Some(radius);
        self
    }

    /// Rests on `rest` with corners `radius` round, as a control does.
    pub fn rest(mut self, rest: Rest, radius: f32) -> Self {
        match rest {
            Rest::Fill(fill) => self.bg(fill, radius),
            Rest::Raised => {
                self.raised = Some((radius, None));
                self
            }
            Rest::Lit(own) => {
                self.raised = Some((radius, Some(own)));
                self
            }
        }
    }

    pub fn tip(mut self, tip: Tooltip) -> Self {
        self.answers.tip = Some(tip);
        self
    }

    /// Says its name when pointed at, such as a button that only shows a glyph.
    pub fn tip_name(self, name: impl Into<SharedString>) -> Self {
        self.tip(Tooltip::named(name))
    }

    /// Acts as the button goes down: what opens or picks from a list does.
    pub fn on_press(mut self, handler: Handler) -> Self {
        self.answers.on_click = Some(handler);
        self.answers.immediate = true;
        self
    }

    /// Nothing under it shows a hover or a tip.
    pub fn blocks(mut self) -> Self {
        self.answers.blocks = true;
        self
    }

    /// Told when the pointer comes onto it.
    pub fn on_hover(mut self, handler: Handler) -> Self {
        self.answers.on_hover = Some(handler);
        self
    }

    pub fn on_point(mut self, handler: Point) -> Self {
        self.answers.on_point = Some(handler);
        self
    }

    /// Told how many rows it scrolled.
    pub fn on_rows(mut self, rows: Rows) -> Self {
        self.answers.on_rows = Some(rows);
        self
    }

    /// Notes where it comes out, for something opening from it.
    pub fn anchor(mut self, key: impl Into<SharedString>) -> Self {
        self.answers.anchor = Some(key.into());
        self
    }

    /// Follows the pointer, as a slider does.
    pub fn slides(mut self, on_change: OnChange) -> Self {
        self.answers.on_change = Some(on_change);
        self
    }
}

#[derive(PartialEq)]
struct Context {
    text: SharedString,
    words: Words,
    lines: Option<usize>,
    styles: Option<Rc<Vec<(Range<usize>, TextStyle)>>>,
}

struct Laid {
    id: NodeId,
    words: Words,
    children: Vec<Laid>,
    /// What it was laid out with, to tell next time whether it changed.
    style: Style,
    leaf: bool,
}

/// A panel's layout, kept from one time it is laid out to the next, so only what changed is
/// worked out again.
#[derive(Default)]
pub struct Layouts {
    taffy: Option<TaffyTree<Context>>,
    root: Option<Laid>,
}

impl Layouts {
    fn resync(&mut self, node: &Node, scale: f32) -> (&mut TaffyTree<Context>, Laid) {
        let taffy = self.taffy.get_or_insert_with(|| {
            let mut taffy = TaffyTree::new();
            taffy.disable_rounding();
            taffy
        });
        let laid = resync(node, Words::base(scale), taffy, self.root.take());
        (taffy, laid)
    }
}

fn leaf_context(node: &Node, words: Words) -> Option<Context> {
    match &node.content {
        Content::Text { text, lines, .. } => Some(Context {
            text: text.clone(),
            words,
            lines: *lines,
            styles: None,
        }),
        Content::Styled {
            text,
            styles,
            lines,
            ..
        } => Some(Context {
            text: text.clone(),
            words,
            lines: *lines,
            styles: Some(Rc::new(styles.clone())),
        }),
        _ => None,
    }
}

fn forget(laid: Laid, taffy: &mut TaffyTree<Context>) {
    for child in laid.children {
        forget(child, taffy);
    }
    let _ = taffy.remove(laid.id);
}

/// Lays `node` over what was laid out before in its place, `old`, changing only what differs.
fn resync(node: &Node, parent: Words, taffy: &mut TaffyTree<Context>, old: Option<Laid>) -> Laid {
    let words = parent.with(node.words);
    let context = leaf_context(node, words);
    let old = match old {
        Some(old) if old.leaf == context.is_some() => old,
        Some(old) => {
            forget(old, taffy);
            return tree(node, parent, taffy);
        }
        None => return tree(node, parent, taffy),
    };
    let style = snapped(&node.style, words.scale);
    if old.style != style {
        taffy
            .set_style(old.id, style.clone())
            .expect("taffy never fails to restyle a node");
    }
    if let Some(context) = context {
        if taffy.get_node_context(old.id) != Some(&context) {
            taffy
                .set_node_context(old.id, Some(context))
                .expect("taffy never fails to change a node");
        }
        return Laid {
            id: old.id,
            words,
            children: Vec::new(),
            style,
            leaf: true,
        };
    }
    let before: Vec<NodeId> = old.children.iter().map(|child| child.id).collect();
    let mut olds = old.children.into_iter();
    let children: Vec<Laid> = node
        .children
        .iter()
        .map(|child| resync(child, words, taffy, olds.next()))
        .collect();
    let ids: Vec<NodeId> = children.iter().map(|child| child.id).collect();
    if ids != before {
        taffy
            .set_children(old.id, &ids)
            .expect("taffy never fails to add a node");
    }
    for gone in olds {
        forget(gone, taffy);
    }
    Laid {
        id: old.id,
        words,
        children,
        style,
        leaf: false,
    }
}

/// On a whole pixel of the screen, halves going toward zero.
fn snap(value: f32, scale: f32) -> f32 {
    let pixels = value * scale;
    (pixels.abs() - 0.5).ceil().copysign(pixels) / scale
}

/// With every length on whole pixels of the screen.
fn snapped(style: &Style, scale: f32) -> Style {
    let side = |side: Dimension| {
        if side.tag() == CompactLength::LENGTH_TAG {
            Dimension::length(snap(side.value(), scale))
        } else {
            side
        }
    };
    let space = |length: LengthPercentage| {
        let raw = length.into_raw();
        if raw.tag() == CompactLength::LENGTH_TAG {
            LengthPercentage::length(snap(raw.value(), scale))
        } else {
            length
        }
    };
    let place = |length: LengthPercentageAuto| {
        let raw = length.into_raw();
        if raw.tag() == CompactLength::LENGTH_TAG {
            LengthPercentageAuto::length(snap(raw.value(), scale))
        } else {
            length
        }
    };
    let mut out = style.clone();
    out.size.width = side(out.size.width);
    out.size.height = side(out.size.height);
    for size in [&mut out.min_size, &mut out.max_size] {
        size.width = place(size.width);
        size.height = place(size.height);
    }
    out.gap.width = space(out.gap.width);
    out.gap.height = space(out.gap.height);
    out.padding.left = space(out.padding.left);
    out.padding.right = space(out.padding.right);
    out.padding.top = space(out.padding.top);
    out.padding.bottom = space(out.padding.bottom);
    for edges in [&mut out.margin, &mut out.inset] {
        edges.left = place(edges.left);
        edges.right = place(edges.right);
        edges.top = place(edges.top);
        edges.bottom = place(edges.bottom);
    }
    out
}

fn tree(node: &Node, parent: Words, taffy: &mut TaffyTree<Context>) -> Laid {
    let words = parent.with(node.words);
    let style = snapped(&node.style, words.scale);
    if let Some(context) = leaf_context(node, words) {
        let id = taffy
            .new_leaf_with_context(style.clone(), context)
            .expect("taffy never fails to add a node");
        return Laid {
            id,
            words,
            children: Vec::new(),
            style,
            leaf: true,
        };
    }
    let children: Vec<Laid> = node
        .children
        .iter()
        .map(|child| tree(child, words, taffy))
        .collect();
    let ids: Vec<NodeId> = children.iter().map(|child| child.id).collect();
    let id = taffy
        .new_with_children(style.clone(), &ids)
        .expect("taffy never fails to add a node");
    Laid {
        id,
        words,
        children,
        style,
        leaf: false,
    }
}

/// What it measures, rounded up to whole pixels of the screen.
fn measured(
    context: &Context,
    known: Size<Option<f32>>,
    available: Size<AvailableSpace>,
    painter: &mut Painter,
    scale: f32,
) -> Size<f32> {
    let size = natural_size(context, known, available, painter, scale);
    Size {
        width: (size.width * scale).ceil() / scale,
        height: (size.height * scale).ceil() / scale,
    }
}

fn natural_size(
    context: &Context,
    known: Size<Option<f32>>,
    available: Size<AvailableSpace>,
    painter: &mut Painter,
    scale: f32,
) -> Size<f32> {
    let words = context.words;
    let style = (words.size, words.weight);
    let line = words.line();
    let room = known.width.or(match available.width {
        AvailableSpace::Definite(width) => Some(width),
        _ => None,
    });
    let fit = words.fit(room, context.lines);
    let (width, rows) = if let Some(styles) = &context.styles {
        let (text, styles) = short_styled(painter, &context.text, styles, style, fit, scale);
        let rich = painter.rich(&text, &styles, words.size, words.weight, fit.wrap(), scale);
        (rich.width, rich.rows.len())
    } else {
        let family = words.family();
        let short = painter.shortened(family, &context.text, style, fit, scale);
        let shown = short.as_deref().unwrap_or(&context.text);
        let rows = painter.row_count(family, shown, style, fit, scale);
        let widest = painter.widest(family, shown, style, scale);
        (fit.wrap().map_or(widest, |wrap| wrap.min(widest)), rows)
    };
    let rows = context.lines.map_or(rows, |most| rows.min(most));
    Size {
        width: known.width.unwrap_or(width.ceil()),
        height: known.height.unwrap_or(rows.max(1) as f32 * line),
    }
}

/// `text` and `styles` as they show once cut to `fit`.
fn short_styled<'a>(
    painter: &mut Painter,
    text: &'a str,
    styles: &'a [(Range<usize>, TextStyle)],
    (size, weight): (f32, u16),
    fit: Fit,
    scale: f32,
) -> (Cow<'a, str>, Cow<'a, [(Range<usize>, TextStyle)]>) {
    match painter.shortened(FONT, text, (size, weight), fit, scale) {
        Some(short) => {
            let styles = cut_styles(styles, short.len());
            (Cow::Owned(short), Cow::Owned(styles))
        }
        None => (Cow::Borrowed(text), Cow::Borrowed(styles)),
    }
}

/// What of `rect` shows through `clip`, which is left, top, right and bottom.
fn seen_part([x, y, w, h]: [f32; 4], clip: Option<[f32; 4]>) -> [f32; 4] {
    let [left, top, right, bottom] = clip.map_or([x, y, x + w, y + h], |clip| {
        overlap([x, y, x + w, y + h], clip)
    });
    [left, top, (right - left).max(0.0), (bottom - top).max(0.0)]
}

#[derive(Clone, Copy)]
enum RuleAt {
    Under,
    Through,
}

const UNDERLINE_DROP: f32 = 0.618;
/// What stands where glass that always shows is drawn: its alpha is how strong the glass is.
const GLAZED: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

/// The name of child `index` of the node named `path`.
fn branch(path: u64, index: usize) -> u64 {
    (path ^ (index as u64 + 1)).wrapping_mul(0x0100_0000_01b3)
}

/// Paints into a [`Built`], from its corner.
pub struct Painting<'a> {
    pub painter: &'a mut Painter,
    pub gpu: &'a Gpu,
    pub scale: f32,
    /// Which output this is on, for what it keeps in the atlas.
    pub owner: u32,
    pub built: Built,
    pub offsets: &'a HashMap<SharedString, f32>,
    /// Where what holds the node being painted is.
    pub holder_rect: [f32; 4],
    /// The hit whose words light up, and the color they rest in.
    pub lighting: Option<(usize, u32)>,
    /// What each place showed the last time.
    pub before: &'a HashMap<u64, Shown>,
    /// Names the node being painted by where it is in the tree.
    pub path: u64,
    /// Where text sits in what holds it, 0 at the start and 1 at the end.
    pub align: f32,
    pub paints: u64,
    /// Text that changes is drawn as it now is rather than turning into it, such as while a view
    /// grows, which moves only what is drawn as part of it.
    pub still: bool,
    /// Everything that cuts off the node being painted, what scrolls with it or not.
    pub full: Option<[f32; 4]>,
    /// What scrolls around the node being painted.
    pub area: Option<usize>,
    /// The list the hover slides along around the node being painted.
    pub list: Option<u64>,
}

/// Which way a child of `node` keeps its place as its width changes: 0 at its start, 1 at its end.
/// An only child in a box that says nothing keeps to where the box itself does, `held`.
fn leaning(node: &Node, index: usize, held: f32) -> f32 {
    let style = &node.style;
    if style.flex_direction == FlexDirection::Column {
        return if style.align_items == AlignItems::CENTER {
            0.5
        } else {
            held
        };
    }
    let justify = style.justify_content;
    let last = node.children.len().saturating_sub(1);
    let spread = justify == JustifyContent::SPACE_BETWEEN;
    let grows = |children: &[Node]| children.iter().any(|child| child.style.flex_grow > 0.0);
    let pushed = grows(&node.children[..index]) || (spread && index > 0);
    let pushes = grows(&node.children[index..]) || (spread && index < last);
    if justify == JustifyContent::FLEX_END || (pushed && !pushes) {
        1.0
    } else if justify == JustifyContent::CENTER {
        0.5
    } else if last == 0 && !spread {
        held
    } else {
        0.0
    }
}

impl Painting<'_> {
    /// Lays `node` out within `room` and returns how big it came out; what it paints goes in the
    /// built panel.
    pub fn paint(&mut self, node: &Node, room: Option<f32>, origin: (f32, f32)) -> (f32, f32) {
        let Some((taffy, laid, size)) = self.lay_out(node, room) else {
            return (0.0, 0.0);
        };
        self.paints += 1;
        self.path = branch(0, self.paints as usize);
        self.node(node, &laid, &taffy, origin, 1.0, None);
        size
    }

    /// Answers the pointer over `rect`, cut off by `clip` and whatever else cuts it off.
    fn hit(&mut self, rect: [f32; 4], clip: Option<[f32; 4]>, hit: Hit) -> usize {
        let list = self
            .list
            .filter(|_| hit.hover.is_some())
            .map(|list| (list, self.path));
        self.built.hits.push(Hit {
            rect: seen_part(rect, self.full),
            raw: seen_part(rect, clip),
            area: self.area,
            list,
            ..hit
        });
        self.built.hits.len() - 1
    }

    /// Something drawn apart from the sprites, which a scroll does not move, so what scrolls
    /// around it is laid out again instead.
    fn drawn_apart(&mut self) {
        self.built.rebuilds(self.area);
    }

    /// How big `node` comes out, without painting it.
    pub fn measure(&mut self, node: &Node, room: Option<f32>) -> (f32, f32) {
        self.lay_out(node, room)
            .map_or((0.0, 0.0), |(.., size)| size)
    }

    fn lay_out(
        &mut self,
        node: &Node,
        room: Option<f32>,
    ) -> Option<(TaffyTree<Context>, Laid, (f32, f32))> {
        let mut taffy: TaffyTree<Context> = TaffyTree::new();
        taffy.disable_rounding();
        let laid = tree(node, Words::base(self.scale), &mut taffy);
        let size = self.compute(&mut taffy, laid.id, room)?;
        Some((taffy, laid, size))
    }

    /// As [`Self::paint`], laying `node` over what `kept` holds from the last time, so only what
    /// changed since is laid out again.
    pub fn paint_kept(
        &mut self,
        node: &Node,
        room: Option<f32>,
        origin: (f32, f32),
        kept: &mut Layouts,
    ) -> (f32, f32) {
        let (taffy, laid) = kept.resync(node, self.scale);
        let Some(size) = self.compute(taffy, laid.id, room) else {
            kept.root = Some(laid);
            return (0.0, 0.0);
        };
        self.paints += 1;
        self.path = branch(0, self.paints as usize);
        self.node(node, &laid, taffy, origin, 1.0, None);
        kept.root = Some(laid);
        size
    }

    /// As [`Self::paint_kept`], this faded and cut to `clip`, answering the pointer unless
    /// `gone`. The sprites it came out as.
    pub fn paint_within(
        &mut self,
        node: &Node,
        origin: (f32, f32),
        (fade, clip): (f32, [f32; 4]),
        gone: bool,
        kept: &mut Layouts,
    ) -> (usize, usize) {
        let from = self.built.sprites.len();
        let (taffy, laid) = kept.resync(node, self.scale);
        if self.compute(taffy, laid.id, None).is_some() {
            let hits = self.built.hits.len();
            let sliding = self.built.sliding.len();
            self.paints += 1;
            self.path = branch(0, self.paints as usize);
            self.full = Some(clip);
            self.node(node, &laid, taffy, origin, fade, Some(clip));
            self.full = None;
            if gone {
                self.built.hits.truncate(hits);
                self.built.sliding.truncate(sliding);
            }
            for sprite in &mut self.built.sprites[from..] {
                *sprite = sprite.within(clip).faded(fade);
            }
        }
        kept.root = Some(laid);
        (from, self.built.sprites.len())
    }

    /// As [`Self::measure`], laying `node` over what `kept` holds from the last time.
    pub fn measure_kept(
        &mut self,
        node: &Node,
        room: Option<f32>,
        kept: &mut Layouts,
    ) -> (f32, f32) {
        let (taffy, laid) = kept.resync(node, self.scale);
        let size = self.compute(taffy, laid.id, room);
        kept.root = Some(laid);
        size.unwrap_or((0.0, 0.0))
    }

    fn compute(
        &mut self,
        taffy: &mut TaffyTree<Context>,
        root: NodeId,
        room: Option<f32>,
    ) -> Option<(f32, f32)> {
        let (painter, scale) = (&mut *self.painter, self.scale);
        let space = Size {
            width: room.map_or(AvailableSpace::MaxContent, AvailableSpace::Definite),
            height: AvailableSpace::MaxContent,
        };
        taffy
            .compute_layout_with_measure(root, space, |inputs, _, context, style| {
                compute_leaf_layout(
                    inputs,
                    style,
                    |_, _| 0.0,
                    |known, available| match context.as_deref() {
                        Some(context) => measured(context, known, available, painter, scale),
                        None => Size::ZERO,
                    },
                )
            })
            .ok()?;
        Some(
            taffy
                .layout(root)
                .map_or((0.0, 0.0), |layout| (layout.size.width, layout.size.height)),
        )
    }

    fn marquee(
        &mut self,
        text: &str,
        slot: Option<f32>,
        on_hover: bool,
        words: Words,
        rect: [f32; 4],
        clip: Option<[f32; 4]>,
        fade: f32,
    ) {
        let slot = slot.unwrap_or(rect[2]);
        let line = self
            .painter
            .line(text, words.size, words.weight, self.scale);
        let top = rect[1] + (rect[3] - words.size * 1.2) / 2.0;
        if line.width <= slot {
            let left = if on_hover {
                (rect[0] + (rect[2] - line.width) / 2.0).round()
            } else {
                rect[0]
            };
            self.painter.text(
                self.gpu,
                &line,
                (left, top),
                solid(words.color),
                self.scale,
                &mut self.built.sprites,
            );
            return;
        }
        let mut sprites = Vec::new();
        self.painter.text(
            self.gpu,
            &line,
            (rect[0], top),
            solid(words.color),
            self.scale,
            &mut sprites,
        );
        self.drawn_apart();
        self.built.marquees.push(Marquee {
            key: self.path,
            hover: on_hover.then_some(self.holder_rect),
            rect: [rect[0], rect[1], slot, rect[3]],
            width: line.width,
            sprites,
            clip,
            fade,
        });
    }

    /// Notes what this place shows; if it changed, it turns into it, and nothing more is needed.
    fn morphed(
        &mut self,
        text: &SharedString,
        words: Words,
        rect: [f32; 4],
        clip: Option<[f32; 4]>,
        fade: f32,
    ) -> bool {
        let mut shown = noted(self.before.get(&self.path), text);
        if self.still {
            shown.from = None;
        }
        let from = shown.from.clone();
        self.built.texts.insert(self.path, shown);
        let Some(from) = from else {
            return false;
        };
        let line = self
            .painter
            .line_in(words.family(), text, words.size, words.weight, self.scale);
        if line.width > rect[2] + 0.5 {
            return false;
        }
        let top = rect[1] + (words.line() - words.size * 1.2) / 2.0;
        // Words in more room than they take start where it does.
        let align = if rect[2] > line.width + 1.0 {
            0.0
        } else {
            self.align
        };
        let change = self.painter.change(
            self.gpu,
            words.family(),
            (from, text),
            (words.size, words.weight),
            solid(words.color),
            ((rect[0], top), align),
            self.scale,
        );
        let mut rest = Vec::new();
        self.painter.text(
            self.gpu,
            &line,
            (rect[0], top),
            solid(words.color),
            self.scale,
            &mut rest,
        );
        self.drawn_apart();
        self.built.morphs.push(MorphText {
            rect,
            align,
            change,
            rest,
            clip,
            fade,
        });
        true
    }

    fn styled(
        &mut self,
        text: &str,
        styles: &[(Range<usize>, TextStyle)],
        links: &[(Range<usize>, String)],
        most: Option<usize>,
        words: Words,
        room: f32,
        (rect, clip): ([f32; 4], Option<[f32; 4]>),
    ) {
        let fit = words.fit(Some(room), most);
        let (text, styles) = short_styled(
            self.painter,
            text,
            styles,
            (words.size, words.weight),
            fit,
            self.scale,
        );
        let (text, styles) = (text.as_ref(), styles.as_ref());
        let rich = self.painter.rich(
            text,
            styles,
            words.size,
            words.weight,
            fit.wrap(),
            self.scale,
        );
        let shown = most.map_or(rich.rows.len(), |most| most.min(rich.rows.len()));
        let line = words.line();
        for (index, row) in rich.rows[..shown].iter().enumerate() {
            let box_top = rect[1] + index as f32 * line;
            let top = box_top + (line - words.size * 1.2) / 2.0;
            for (from, wide, style) in &row.marks {
                let style = styles[*style].1;
                let x = rect[0] + from;
                if style.code || style.covered {
                    let ground = if style.covered {
                        solid(SURFACE1)
                    } else {
                        tinted(SURFACE1, CONTROL_ALPHA)
                    };
                    let left = (x * self.scale).round() / self.scale;
                    let right = ((x + wide) * self.scale).round() / self.scale;
                    self.built.sprites.push(Sprite::shape(
                        [left, box_top, right - left, line],
                        ground,
                        0.0,
                        2.0,
                    ));
                }
            }
            self.painter.rich_row(
                self.gpu,
                row,
                (rect[0], top),
                solid(words.color),
                self.scale,
                &mut self.built.sprites,
            );
            for (from, wide, style) in &row.marks {
                let index = *style;
                let style = styles[index].1;
                let x = rect[0] + from;
                let tint = solid(if style.link { ACCENT } else { words.color });
                if style.underline {
                    let at = self.rule_at(words, box_top, RuleAt::Under);
                    self.rule(x, at, *wide, tint);
                }
                if style.strike {
                    let at = self.rule_at(words, box_top, RuleAt::Through);
                    self.rule(x, at, *wide, tint);
                }
                let range = &styles[index].0;
                if let Some((_, address)) =
                    links.iter().find(|(link, _)| link.contains(&range.start))
                {
                    let address = address.clone();
                    self.hit(
                        [x, box_top, *wide, line],
                        clip,
                        Hit {
                            on_click: Some(Rc::new(move |_| crate::launch::open(&address, "Link"))),
                            ..Hit::default()
                        },
                    );
                }
            }
        }
    }

    /// Where a line under or through text is, down from a row that starts at `top`.
    fn rule_at(&mut self, words: Words, top: f32, at: RuleAt) -> f32 {
        let (ascent, descent) = self
            .painter
            .reach_of(words.family(), words.size, words.weight);
        let baseline = (words.line() - ascent - descent) / 2.0 + ascent;
        top + match at {
            RuleAt::Under => baseline + descent * UNDERLINE_DROP,
            RuleAt::Through => (ascent * 0.5 + baseline) * 0.5,
        }
    }

    /// A line of one device pixel or more, on whole pixels.
    fn rule(&mut self, x: f32, y: f32, width: f32, tint: [f32; 4]) {
        let scale = self.scale;
        let wide = (width * scale).round().max(1.0) / scale;
        let thick = scale.round().max(1.0) / scale;
        self.built.sprites.push(Sprite::shape(
            [snap(x, scale), snap(y, scale), wide, thick],
            tint,
            0.0,
            2.0,
        ));
    }

    fn words(&mut self, text: &str, words: Words, lines: Option<usize>, room: f32, rect: [f32; 4]) {
        let tint = solid(words.color);
        let top = |row: usize| {
            rect[1] + row as f32 * words.line() + (words.line() - words.size * 1.2) / 2.0
        };
        let rows = self.painter.fitted(
            words.family(),
            text,
            (words.size, words.weight),
            words.fit(Some(room), lines),
            self.scale,
        );
        let first = self.built.sprites.len();
        for (row, line) in rows.iter().enumerate() {
            let left = if words.centred {
                rect[0] + ((room - line.width) / 2.0).max(0.0)
            } else {
                rect[0]
            };
            self.painter.text(
                self.gpu,
                line,
                (left, top(row)),
                tint,
                self.scale,
                &mut self.built.sprites,
            );
            if words.strike {
                let box_top = rect[1] + row as f32 * words.line();
                let at = self.rule_at(words, box_top, RuleAt::Through);
                self.rule(left, at, line.width, tint);
            }
        }
        if let Some((hit, rest)) = self.lighting
            && rest == words.color
            && let Some((_, sprites)) = &mut self.built.hits[hit].lit
        {
            sprites.push((first, self.built.sprites.len()));
        }
    }

    fn node(
        &mut self,
        node: &Node,
        laid: &Laid,
        taffy: &TaffyTree<Context>,
        (ox, oy): (f32, f32),
        fade: f32,
        clip: Option<[f32; 4]>,
    ) {
        let Ok(layout) = taffy.layout(laid.id) else {
            return;
        };
        if node.hidden {
            return;
        }
        if let Some(name) = node.name {
            self.path = name;
        }
        let full = self.full;
        let areas_before = self.built.scrolling.len();
        let (raw_x, raw_y) = (ox + layout.location.x, oy + layout.location.y);
        let (x, y) = (snap(raw_x, self.scale), snap(raw_y, self.scale));
        let w = snap(raw_x + layout.size.width, self.scale) - x;
        let h = snap(raw_y + layout.size.height, self.scale) - y;
        let rect = [x, y, w, h];
        let fade = fade * node.opacity;
        let first = self.built.sprites.len();
        let eases_before = self.built.eases.len();
        let answers_before = (self.built.hits.len(), self.built.sliding.len());
        if let Some((tint, radius)) = node.glow {
            self.built.sprites.push(Sprite::drop_shadow(
                rect, tint, radius, GLOW_SIGMA, GLOW_DROP,
            ));
        }
        if let Some(radius) = node.shadow {
            self.built.sprites.push(Sprite::shadow(
                [
                    x - SHADOW_SPREAD,
                    y - SHADOW_SPREAD,
                    w + 2.0 * SHADOW_SPREAD,
                    h + 2.0 * SHADOW_SPREAD,
                ],
                [0.0, 0.0, 0.0, SHADOW_ALPHA],
                radius,
                SHADOW_SPREAD,
                0.0,
            ));
        }
        if let Some((depth, radius)) = node.depth {
            self.built.sprites.extend(depth.under(rect, radius));
        }
        if let Some(radius) = node.card {
            self.built.sprites.extend([
                Sprite::drop_shadow(
                    rect,
                    tinted(CRUST, CARD_SHADOW_ALPHA),
                    radius,
                    CARD_SHADOW_SIGMA,
                    CARD_SHADOW_DROP,
                ),
                Sprite::shape(rect, tinted(CRUST, CARD_UNDER_ALPHA), radius, 2.0),
                Sprite::shape(rect, [0.0; 4], radius, 2.0).carded(solid(TINT), false),
            ]);
        }
        if let Some((radius, lit)) = node.raised {
            let glass = Sprite::shape(rect, [0.0; 4], radius, 2.0);
            self.built.sprites.extend([
                Sprite::drop_shadow(
                    rect,
                    tinted(CRUST, RAISED_SHADOW_ALPHA),
                    radius,
                    RAISED_SHADOW_SIGMA,
                    RAISED_SHADOW_DROP,
                ),
                Sprite::shape(rect, tinted(CRUST, RAISED_UNDER_ALPHA), radius, 2.0),
                match lit {
                    Some(own) => glass.lit_glass(solid(own)),
                    None => glass.carded(solid(TINT), true),
                },
            ]);
        }
        if let Some(radius) = node.chosen {
            self.built
                .sprites
                .push(Sprite::shape(rect, [0.0; 4], radius, 2.0).glassed(
                    solid(TINT),
                    [w / 2.0, h / 2.0],
                    0.0,
                    true,
                ));
        }
        if let Some((tint, radius)) = node.fill {
            self.built
                .sprites
                .push(Sprite::shape(rect, tint, radius, 2.0).fading_down(node.fill_fade));
        }
        if let Some((depth, radius)) = node.depth {
            self.built.sprites.extend(depth.over(rect, radius));
        }
        if let Some((tint, radius)) = node.wash {
            self.built.sprites.push(Sprite::wash(rect, tint, radius));
        }
        if let Some((tint, radius)) = node.ring {
            self.built
                .sprites
                .push(Sprite::ring(rect, tint, radius, 2.0));
        }
        if let Some(tint) = node.top_line {
            self.built
                .sprites
                .push(Sprite::shape([x, y, w, 1.0], tint, 0.0, 2.0));
        }
        if let Some((radius, tone)) = node.glass {
            self.built
                .sprites
                .push(Sprite::shape(rect, GLAZED, radius, 2.0));
            let at = self.built.sprites.len() - 1;
            self.built.glazed.push((self.path, at, tone));
        }
        let hover = node.answers.hover.map(|radius| {
            self.built
                .sprites
                .push(Sprite::shape(rect, [0.0; 4], radius, 2.0));
            self.built.sprites.len() - 1
        });
        match &node.content {
            Content::None => {}
            Content::Text { text, lines, moves } => {
                if !*moves || !self.morphed(text, laid.words, rect, full, fade) {
                    self.words(text, laid.words, *lines, layout.size.width, rect);
                }
            }
            Content::Glyph(path, tint) => self.painter.glyph_icon(
                self.gpu,
                path,
                rect,
                solid(*tint),
                self.scale,
                &mut self.built.sprites,
            ),
            Content::Picture(picture, framing) => {
                let start = self.built.sprites.len();
                self.painter.picture(
                    self.gpu,
                    picture,
                    *framing,
                    rect,
                    self.scale,
                    &mut self.built.sprites,
                );
                for sprite in &mut self.built.sprites[start..] {
                    *sprite = sprite.rounded(node.rounding);
                }
            }
            Content::Drawing(key, drawing) => self.painter.drawing(
                self.gpu,
                &format!("{}-{key}", self.owner),
                drawing,
                (x, y),
                self.scale,
                &mut self.built.sprites,
            ),
            Content::Chart(series, phase) => {
                self.drawn_apart();
                self.built.charts.push(Chart {
                    rect,
                    series: series.clone(),
                    phase: *phase,
                    clip: full,
                    fade,
                });
            }
            Content::Countdown(countdown) => {
                let mut countdown = countdown.as_ref().clone();
                countdown.rect = rect;
                countdown.opacity = fade;
                countdown.clip = full;
                self.drawn_apart();
                self.built.countdowns.push(countdown);
            }
            Content::Sprites(own) => self
                .built
                .sprites
                .extend(own.iter().map(|sprite| sprite.moved(x, y))),
            Content::Marquee {
                text,
                slot,
                on_hover,
            } => self.marquee(text, *slot, *on_hover, laid.words, rect, full, fade),
            Content::Caret => {
                self.drawn_apart();
                self.built.carets.push((rect, full));
            }
            Content::Pulse(kind, tint, radius) => {
                self.drawn_apart();
                self.built.pulses.push(Pulse {
                    rect,
                    tint: *tint,
                    radius: *radius,
                    kind: *kind,
                    clip: full,
                    fade,
                });
            }
            Content::Stripes(tint) => {
                let own = [x, y, x + w, y + h];
                let mut at = x - h;
                while at < x + w {
                    self.built
                        .sprites
                        .push(Sprite::line((at, y + h), (at + h, y), STRIPE_W, *tint).within(own));
                    at += STRIPE_EVERY;
                }
            }
            Content::Gridlines(count, tint) if *count >= 2 => {
                let segments = (*count - 1) as f32;
                for index in 0..*count {
                    let at = x + w * (index as f32 / segments);
                    let mut down = y;
                    while down < y + h {
                        let end = (down + DASH).min(y + h);
                        self.built.sprites.push(Sprite::shape(
                            [at - 0.5, down, 1.0, end - down],
                            *tint,
                            0.0,
                            2.0,
                        ));
                        down += DASH_EVERY;
                    }
                }
            }
            Content::Gridlines(..) => {}
            Content::Styled {
                text,
                styles,
                links,
                lines,
            } => self.styled(
                text,
                styles,
                links,
                *lines,
                laid.words,
                layout.size.width,
                (rect, clip),
            ),
        }
        let answers = &node.answers;
        if let Some(key) = &answers.anchor {
            if let Some(area) = self.area {
                self.built
                    .scrolled_anchors
                    .insert(key.clone(), (area, rect));
            }
            self.built.anchors.insert(key.clone(), rect);
        }
        let mut hit_at = None;
        if answers.on_click.is_some()
            || answers.on_right.is_some()
            || answers.hover.is_some()
            || answers.tip.is_some()
            || answers.on_hover.is_some()
            || answers.on_point.is_some()
            || answers.on_rows.is_some()
            || answers.lit.is_some()
            || answers.blocks
        {
            hit_at = Some(self.hit(
                rect,
                clip,
                Hit {
                    hover,
                    typing: answers.typing.then_some(self.path),
                    on_click: answers.on_click.clone(),
                    on_right: answers.on_right.clone(),
                    on_hover: answers.on_hover.clone(),
                    on_point: answers.on_point.clone(),
                    on_rows: answers.on_rows.clone(),
                    tip: answers.tip.clone(),
                    immediate: answers.immediate,
                    blocks: answers.blocks,
                    from: first,
                    to: first,
                    lit: answers.lit.map(|tint| (solid(tint), Vec::new())),
                    ..Hit::default()
                },
            ));
        }
        let mine = [x - node.aside, y, x + w + node.aside, y + h];
        let own_clip = node
            .clip
            .then(|| clip.map_or(mine, |outer| overlap(mine, outer)));
        let own_full = node
            .clip
            .then(|| full.map_or(mine, |outer| overlap(mine, outer)));
        let mut inner = own_clip.or(clip);
        let area = self.area;
        let mut offset = 0.0;
        let mut scrolled = None;
        if let Some(key) = &node.scroll {
            let bottom = laid
                .children
                .iter()
                .filter_map(|child| taffy.layout(child.id).ok())
                .map(|child| child.location.y + child.size.height)
                .fold(0.0, f32::max);
            let room = (bottom - h).max(0.0);
            let reach = room.min(node.scroll_reach).max(0.0);
            let start = if node.follows { reach } else { 0.0 };
            offset = match node.scroll_at {
                Some(at) => at.clamp(0.0, reach),
                None => self.offsets.get(key).copied().unwrap_or(start).min(reach),
            };
            let at = self.built.scrolling.len();
            let seen = own_full.unwrap_or(mine);
            scrolled = Some(at);
            self.built.scrolling.push(Scrolling {
                key: key.clone(),
                rect,
                reach: if node.scroll_at.is_some() { 0.0 } else { reach },
                follows: node.follows,
                from: self.built.sprites.len(),
                to: 0,
                parent: area,
                painted: offset,
                start,
                most: reach,
                fixed: node.scroll_at.is_some(),
                clip: own_clip.unwrap_or(mine),
                soft: node.soft.then(|| room.min(node.soft_reach).max(0.0)),
                spill: node.spill,
                redraws_after: node.redraws_after,
                rebuilds: false,
                moved: 0.0,
                carried: 0.0,
                seen,
            });
            self.area = Some(at);
            inner = None;
        }
        self.full = own_full.or(full);
        let lighting = self.lighting;
        if answers.lit.is_some() {
            self.lighting = hit_at.map(|hit| (hit, laid.words.color));
        }
        let holder_rect = std::mem::replace(&mut self.holder_rect, rect);
        let align = self.align;
        let path = self.path;
        let list = self.list;
        self.list = if node.glides {
            Some(path)
        } else {
            list.filter(|_| node.joins)
        };
        for (index, (child, laid)) in node.children.iter().zip(&laid.children).enumerate() {
            self.path = branch(path, index);
            self.align = leaning(node, index, align);
            self.node(child, laid, taffy, (raw_x, raw_y - offset), fade, inner);
        }
        self.path = path;
        self.list = list;
        self.align = align;
        self.lighting = lighting;
        self.holder_rect = holder_rect;
        self.area = area;
        self.full = full;
        if let Some(at) = scrolled {
            self.built.scrolling[at].to = self.built.sprites.len();
        }
        let count = self.built.sprites.len();
        if node.turn != 0.0 {
            for sprite in &mut self.built.sprites[first..count] {
                sprite.params[3] = node.turn;
            }
        }
        if let Some(group) = &node.answers.shown_in {
            self.built.reveals.push(Reveal {
                group: group.clone(),
                from: first,
                to: count,
            });
        }
        if node.answers.pulsing {
            self.built.pulsing.push((first, count));
        }
        if let Some(at) = hit_at {
            self.built.hits[at].to = count;
        }
        if let Some(key) = &answers.anchor {
            self.built.anchored.insert(key.clone(), (first, count));
        }
        if node.inert {
            self.built.hits.truncate(answers_before.0);
            self.built.sliding.truncate(answers_before.1);
        }
        for (index, (easing, value, config)) in node.eases.iter().enumerate() {
            let easing = match *easing {
                Easing::Wide { .. } => Easing::Wide {
                    whole: self.holder_rect[2],
                },
                Easing::Along => Easing::Shift {
                    x: self.holder_rect[2],
                    y: 0.0,
                },
                Easing::Stretch { .. } => Easing::Stretch { left: x },
                Easing::Beside => Easing::Shift { x: 1.0, y: 0.0 },
                easing => easing,
            };
            let value = match node.eases[index].0 {
                Easing::Beside => x - self.holder_rect[0],
                Easing::Down { bottom } => y - self.holder_rect[1] + if bottom { h } else { 0.0 },
                _ => *value,
            };
            self.built.eases.push(Ease {
                key: branch(path, EASES + index),
                from: first,
                to: count,
                easing,
                value,
                config: *config,
                follows: None,
            });
        }
        if let Some(on_change) = &answers.on_change {
            let eases = &mut self.built.eases[eases_before..];
            let fill = eases
                .iter()
                .find(|ease| matches!(ease.easing, Easing::Wide { .. }))
                .map(|ease| (ease.key, ease.value));
            for ease in eases {
                ease.follows = Some(rect);
            }
            self.drawn_apart();
            self.built.sliding.push(Sliding {
                key: path,
                rect,
                seen: seen_part(rect, full),
                on_change: on_change.clone(),
                fill,
                from: first,
                to: count,
            });
        }
        if let Some(busy) = node.busy {
            self.drawn_apart();
            self.built.beams.push(Beamed {
                key: path,
                busy,
                rect,
                radius: node.beam_radius,
                clip: full,
                fade,
            });
        }
        if node.rises {
            self.built.rises.push(Rise {
                key: path,
                from: first,
                to: count,
                delay: node.rise_delay,
            });
        }
        let scrolls: Vec<(usize, usize)> = self.built.scrolling[areas_before..]
            .iter()
            .filter(|scrolling| scrolling.parent == area)
            .map(|scrolling| (scrolling.from, scrolling.to))
            .collect();
        let covers = Covers {
            rects: node
                .covers
                .rects
                .map(|[left, top, w, h]| [x + left, y + top, w, h]),
            ..node.covers
        };
        for (at, sprite) in self.built.sprites[first..count].iter_mut().enumerate() {
            if node.covers != Covers::NONE {
                *sprite = sprite.under(covers);
            }
            if node.opacity < 1.0 {
                *sprite = sprite.faded(node.opacity);
            }
            let at = first + at;
            let scrolling = scrolls.iter().any(|&(from, to)| (from..to).contains(&at));
            let glides_out = Some(at) == hover;
            let casts_out = (node.card.is_some() || node.raised.is_some()) && at == first;
            if let Some(clip) = own_clip.filter(|_| !scrolling && !glides_out && !casts_out) {
                *sprite = sprite.within(clip);
            }
        }
    }
}

#[cfg(test)]
#[path = "node_test.rs"]
mod tests;
