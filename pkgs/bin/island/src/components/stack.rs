//! Cards stacked down a list, each at its own place as the list moves: sliding and fading in and
//! out, the edges of cards folded behind one peeking out below it, and an empty state while there
//! are none; two lists passing side by side, and lines opening over a list.

use crate::{
    panel::{Block, Cover, EmptyView, FrameView, Listed, Place, Placed, SharedString},
    ui::INSET,
};

use super::{
    card::{Layer, Look, Motion},
    empty::PANEL_H,
};

/// Between one card and the next.
pub const GAP: f32 = 8.0;
/// How tall each edge showing below a front card is, nearest first: one for each card folded
/// behind it, up to two.
pub const PEEKS: [f32; 2] = [10.0, 8.0];
/// How far in from the sides a card sits, by how many lie over it.
const INSETS: [f32; PEEKS.len() + 2] = [0.0, 12.0, 26.0, 40.0];
/// How far below the front card's bottom its own is, likewise.
const DROPS: [f32; PEEKS.len() + 2] = [0.0, PEEKS[0], PEEKS[0] + PEEKS[1], PEEKS[0] + PEEKS[1]];
/// The frame each edge is the bottom of, tall enough for its rounded corners.
const PEEK_DRAWN: f32 = 40.0;
/// Between two lists as they pass: wide enough that the leaving one is past the island's edge
/// before the spring slows at the end, or its edge lingers in the panel's padding.
const ACROSS_GAP: f32 = 96.0;
/// How tall each line over a list is.
const ABOVE_H: f32 = 28.0;

pub struct Card {
    pub y: f32,
    /// Moved this far right, such as one dragged or thrown aside.
    pub offset: f32,
    pub height: f32,
    pub opacity: f32,
    /// How many places behind the front it still is, coming forward from under one that left.
    pub behind: f32,
    pub peeks: Option<Peeks>,
    /// On its way out, so the pointer goes through it.
    pub leaving: bool,
    pub block: Block,
}

pub struct Peeks {
    pub id: SharedString,
    /// How far out each edge is, nearest first: 1 while folded, 0 once spread out.
    pub out: [f32; PEEKS.len()],
}

pub struct Empty {
    pub view: EmptyView,
    pub opacity: f32,
}

pub struct Scroll {
    pub visible: f32,
    pub still: f32,
}

pub struct Stack {
    pub width: f32,
    /// Back to front.
    pub cards: Vec<Card>,
    pub height: f32,
    pub scroll: Option<Scroll>,
    pub empty: Option<Empty>,
    /// Names the list whose rows they are, the hover then gliding from one to the next.
    pub glides: Option<SharedString>,
}

fn place(y: f32, height: f32, opacity: f32) -> Place {
    Place {
        inset: 0.0,
        offset: 0.0,
        covers: Default::default(),
        y,
        height,
        opacity,
        drawn: None,
        leaving: false,
    }
}

/// What `by_place` gives for a card `behind` others, between two places as it moves.
fn at_place(by_place: &[f32], behind: f32) -> f32 {
    let last = by_place.len() - 1;
    let behind = behind.clamp(0.0, last as f32);
    let near = by_place[behind as usize];
    let far = by_place[(behind as usize + 1).min(last)];
    near + (far - near) * behind.fract()
}

/// How far in from its sides the surface of a card `behind` others is.
pub fn drawn_in(behind: f32) -> f32 {
    at_place(&INSETS, behind)
}

/// The edges below a card `front` places behind the front whose bottom is at `bottom`, nearest
/// first.
fn peeks(peeks: &Peeks, bottom: f32, front: f32) -> Vec<(Place, Block)> {
    let mut y = bottom;
    peeks
        .out
        .into_iter()
        .enumerate()
        .map(|(index, out)| {
            let behind = front + (index + 1) as f32;
            let shown = (INSETS.len() as f32 - 1.0 - behind).clamp(0.0, 1.0);
            (index, behind, out, out * shown)
        })
        .filter(|(.., opacity)| *opacity > 0.001)
        .map(|(index, behind, out, opacity)| {
            let inset = drawn_in(behind);
            let height = (at_place(&DROPS, behind) - at_place(&DROPS, behind - 1.0)) * out;
            let at = Place {
                inset,
                offset: 0.0,
                covers: Default::default(),
                y,
                height,
                opacity,
                drawn: Some(PEEK_DRAWN),
                leaving: false,
            };
            y += height;
            let frame = FrameView {
                id: format!("{}-peek-{index}", peeks.id).into(),
                look: Look::Layered(Layer {
                    behind,
                    ..Layer::default()
                }),
                on_click: None,
                on_hover: None,
                on_dismiss: None,
                countdown: None,
                selected: false,
                motion: Motion::Still,
                shown_height: None,
                min_height: None,
            };
            (at, Block::Frame(frame, Vec::new()))
        })
        .collect()
}

/// Left, top, width and height of the surface of what is placed in a list `width` wide.
fn surface(place: &Place, drawn_in: f32, width: f32) -> [f32; 4] {
    let inset = place.inset + drawn_in;
    [
        place.offset + inset,
        place.y,
        width - 2.0 * inset,
        place.height,
    ]
}

/// How much of `a` lies under `b`.
fn shared(a: [f32; 4], b: [f32; 4]) -> f32 {
    let across = (a[0] + a[2]).min(b[0] + b[2]) - a[0].max(b[0]);
    let down = (a[1] + a[3]).min(b[1] + b[3]) - a[1].max(b[1]);
    across.max(0.0) * down.max(0.0)
}

/// Glass shows what it lies on, so what a card lies over is hidden there instead: by the two
/// cards hiding most of it.
fn cover(blocks: &mut [(Place, Block)], width: f32) {
    let cards: Vec<Option<([f32; 4], f32)>> = blocks
        .iter()
        .map(|(place, block)| match block {
            Block::Frame(frame, _) if place.drawn.is_none() => match frame.look {
                Look::Layered(layer) => {
                    Some((surface(place, layer.drawn_in, width), place.opacity))
                }
                _ => None,
            },
            _ => None,
        })
        .collect();
    for (index, (place, _)) in blocks.iter_mut().enumerate() {
        let own = surface(place, 0.0, width);
        let mut over: Vec<([f32; 4], f32, f32)> = cards[index + 1..]
            .iter()
            .flatten()
            .map(|&(rect, by)| (rect, by, shared(own, rect) * by))
            .filter(|(.., hidden)| *hidden > 0.5)
            .collect();
        over.sort_by(|a, b| b.2.total_cmp(&a.2));
        for (cover, ([x, y, w, h], by, _)) in place.covers.iter_mut().zip(over) {
            *cover = Cover {
                rect: [x - place.inset - place.offset, y - place.y, w, h],
                by,
            };
        }
    }
}

/// The edges of those folded behind a card are drawn before it, so it covers them. One that scrolls
/// is never shorter than its empty state, so its panel does not shrink only to grow back as the
/// last card leaves.
pub fn stack(stack: Stack) -> Block {
    let mut blocks = Vec::new();
    for card in stack.cards {
        if card.opacity <= 0.001 {
            continue;
        }
        let y = card.y + at_place(&DROPS, card.behind);
        if let Some(behind) = &card.peeks {
            blocks.extend(peeks(behind, y + card.height, card.behind));
        }
        let at = Place {
            offset: card.offset,
            leaving: card.leaving,
            ..place(y, card.height, card.opacity)
        };
        blocks.push((at, card.block));
    }
    cover(&mut blocks, stack.width);
    let empty = stack.empty.is_some();
    if let Some(Empty { view, opacity }) = stack.empty {
        let view = EmptyView {
            height: Some(PANEL_H),
            ..view
        };
        blocks.push((place(0.0, PANEL_H, opacity), Block::Empty(view)));
    }
    let (height, visible, still) = match stack.scroll {
        None if !empty => (stack.height, None, stack.height),
        scroll => {
            let (visible, still) =
                scroll.map_or((0.0, 0.0), |scroll| (scroll.visible, scroll.still));
            let visible = visible.max(PANEL_H);
            (stack.height.max(visible), Some(visible), still.max(visible))
        }
    };
    Block::Placed(Placed {
        width: stack.width,
        height,
        visible,
        still,
        rewind: None,
        aside: INSET,
        spill: INSET,
        list: stack.glides.map(|scroll| Listed {
            scroll,
            ..Listed::default()
        }),
        blocks,
    })
}

/// `left` moving out as `right` moves in, `at` of the way across, as their tabs sit side by side;
/// the other way round unless `rightwards`. Both stay whole, so nothing blanks or shows through
/// the other on the way, and the one leaving scrolls back to the top as it goes, so the one coming
/// in arrives at its top.
pub fn across(left: Block, right: Block, at: f32, rightwards: bool) -> Block {
    let (mut left, mut right) = match (left, right) {
        (Block::Placed(left), Block::Placed(right)) => (left, right),
        (_, right) => return right,
    };
    let width = left.width.max(right.width);
    let travel = width + ACROSS_GAP;
    let (leaving, coming, left_to_go) = if rightwards {
        (&left, &right, 1.0 - at)
    } else {
        (&right, &left, at)
    };
    let out_of_view = |list: &Placed| (list.still - list.visible.unwrap_or(list.still)).max(0.0);
    let rewind = Some(out_of_view(leaving) * left_to_go);
    let coming_out_of_view = out_of_view(coming);
    for (place, _) in &mut left.blocks {
        place.offset -= at * travel;
    }
    for (place, _) in &mut right.blocks {
        place.offset += (1.0 - at) * travel;
    }
    let visible = left
        .visible
        .zip(right.visible)
        .map(|(left, right)| left + (right - left) * at);
    left.blocks.append(&mut right.blocks);
    Block::Placed(Placed {
        width,
        height: left.height.max(right.height),
        visible,
        // Its edges are the coming one's from the start, so they are there as it comes in.
        still: visible.unwrap_or(0.0) + coming_out_of_view,
        rewind,
        aside: 0.0,
        spill: INSET,
        list: None,
        blocks: left.blocks,
    })
}

/// `above` opening over `list`, `open` of the way out, the list moving down to make room.
pub fn opening(list: Block, above: Vec<Block>, open: f32) -> Vec<Block> {
    let open = open.clamp(0.0, 1.0);
    if above.is_empty() || open <= 0.001 {
        return vec![list];
    }
    let Block::Placed(mut placed) = list else {
        let mut blocks = above;
        blocks.push(list);
        return blocks;
    };
    let room = (above.len() as f32 * ABOVE_H + GAP) * open;
    for (place, _) in &mut placed.blocks {
        place.y += room;
    }
    let lines = above.into_iter().enumerate().map(|(index, block)| {
        let at = Place {
            inset: 0.0,
            offset: 0.0,
            covers: Default::default(),
            y: index as f32 * ABOVE_H * open,
            height: ABOVE_H * open,
            opacity: open,
            drawn: Some(ABOVE_H),
            leaving: false,
        };
        (at, block)
    });
    placed.blocks.splice(0..0, lines);
    placed.height += room;
    placed.still += room;
    placed.visible = placed.visible.map(|visible| visible + room);
    vec![Block::Placed(placed)]
}

#[cfg(test)]
#[path = "stack_test.rs"]
mod tests;
