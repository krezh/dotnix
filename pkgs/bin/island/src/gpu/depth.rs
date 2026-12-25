//! How a strip's track sinks into the panel and what is picked in it stands up from the track:
//! the shadows and light lines drawn round a shape's fill.

use super::{renderer::Sprite, widget::tinted};
use crate::theme::{CARD_UNDER_ALPHA, CRUST, TINT};

/// The track's fill.
pub const TRACK_ALPHA: u8 = 0x57;
const TRACK_RING_ALPHA: u8 = 0x73;
const TRACK_SHADE: f32 = 0.55;
const TRACK_SHADE_SIGMA: f32 = 1.2;
const LIP_ALPHA: u8 = 0x12;
/// A light line one pixel thick, as near a hard edge as the shadow's blur allows.
const LINE_SIGMA: f32 = 0.3;
const NEAR_SHADOW: f32 = 0.5;
const NEAR_SIGMA: f32 = 1.0;
const FAR_SHADOW: f32 = 0.22;
const FAR_SIGMA: f32 = 4.0;
const FAR_DROP: f32 = 3.0;
const CARD_FAR: f32 = 0.6;
const CARD_FAR_SIGMA: f32 = 7.0;
const CARD_FAR_DROP: f32 = 5.0;
const CARD_NEAR: f32 = 0.67;
/// How far a card's light reaches across and down.
const GLOW_REACH: (f32, f32) = (250.0, 130.0);
/// The light down what lies on glass of its own, at its top and its foot.
const LIT_TOP: f32 = 0.075;
const LIT_FOOT: f32 = 0.02;
const BUTTON_SHADOW: f32 = 0.3;
const BUTTON_LIGHT_ALPHA: u8 = 0x17;
const BEAD_SHADOW: f32 = 0.5;
const BEAD_SIGMA: f32 = 1.5;
const BEAD_LIGHT: f32 = 0.3;

#[derive(Clone, Copy)]
pub enum Depth {
    /// A strip's track: a groove with a shade inside its top edge, a dark ring and a light line
    /// round its edge.
    Sunken,
    /// What is picked in a strip, standing on the track with this under its glass, so the groove
    /// does not show through. The glass gives it its light along the top.
    Raised([f32; 4]),
    /// A small tag standing a little off what it sits on.
    Proud,
    /// A card of glass this strong, as a share of a card's, in this edge at its top and at its foot.
    Card {
        glass: f32,
        edge: ([f32; 4], [f32; 4]),
        /// How strong its shadow is: none for one lying behind another.
        casts: f32,
        /// Light in this color, premultiplied, from this far in from its left and top.
        glow: Option<([f32; 4], (f32, f32))>,
    },
    /// What lies on a piece of glass of its own, which gives it its shape: only a light down it, and
    /// an edge in this color when it has one.
    Lit {
        edge: Option<[f32; 4]>,
        /// As a card's.
        glow: Option<([f32; 4], (f32, f32))>,
    },
    /// Something small in a solid color, such as a check box, lit along its top.
    Bead,
}

fn black(alpha: f32) -> [f32; 4] {
    [0.0, 0.0, 0.0, alpha]
}

impl Depth {
    /// Drawn before the shape's fill.
    pub fn under(self, rect: [f32; 4], radius: f32) -> Vec<Sprite> {
        match self {
            Self::Sunken => {
                let [x, y, w, h] = rect;
                vec![Sprite::ring(
                    [x - 1.0, y - 1.0, w + 2.0, h + 2.0],
                    tinted(TINT, LIP_ALPHA),
                    radius + 1.0,
                    2.0,
                )]
            }
            Self::Raised(base) => vec![
                Sprite::drop_shadow(rect, black(FAR_SHADOW), radius, FAR_SIGMA, FAR_DROP),
                Sprite::drop_shadow(rect, black(NEAR_SHADOW), radius, NEAR_SIGMA, 1.0),
                Sprite::shape(rect, base, radius, 2.0),
            ],
            Self::Proud => vec![Sprite::drop_shadow(
                rect,
                black(BUTTON_SHADOW),
                radius,
                NEAR_SIGMA,
                1.0,
            )],
            Self::Card {
                glass, casts, glow, ..
            } => {
                let mut under = Vec::with_capacity(5);
                if casts > 0.0 {
                    under.extend([
                        Sprite::drop_shadow(
                            rect,
                            black(CARD_FAR * casts),
                            radius,
                            CARD_FAR_SIGMA,
                            CARD_FAR_DROP,
                        ),
                        Sprite::drop_shadow(
                            rect,
                            black(CARD_NEAR * casts),
                            radius,
                            NEAR_SIGMA,
                            1.0,
                        ),
                    ]);
                }
                under.extend([
                    Sprite::shape(rect, tinted(CRUST, CARD_UNDER_ALPHA), radius, 2.0),
                    Sprite::shape(rect, [0.0; 4], radius, 2.0)
                        .carded(tinted(TINT, 0xff).map(|channel| channel * glass), false),
                ]);
                if let Some((color, at)) = glow {
                    under.push(Sprite::wash_from(rect, color, radius, at, GLOW_REACH));
                }
                under
            }
            Self::Lit { glow, .. } => {
                let light = tinted(TINT, 0xff).map(|channel| channel * LIT_TOP);
                let mut under = vec![
                    Sprite::shape(rect, light, radius, 2.0).fading_down(1.0 - LIT_FOOT / LIT_TOP),
                ];
                if let Some((color, at)) = glow {
                    under.push(Sprite::wash_from(rect, color, radius, at, GLOW_REACH));
                }
                under
            }
            Self::Bead => vec![Sprite::drop_shadow(
                rect,
                black(BEAD_SHADOW),
                radius,
                BEAD_SIGMA,
                1.0,
            )],
        }
    }

    /// Drawn over the shape's fill.
    pub fn over(self, rect: [f32; 4], radius: f32) -> Vec<Sprite> {
        match self {
            Self::Sunken => vec![
                Sprite::inner_shadow(rect, black(TRACK_SHADE), radius, TRACK_SHADE_SIGMA, 1.0),
                Sprite::ring(rect, tinted(CRUST, TRACK_RING_ALPHA), radius, 2.0),
            ],
            Self::Raised(_) => Vec::new(),
            Self::Card {
                edge: (top, foot), ..
            } => {
                let mut over = vec![Sprite::ring(rect, foot, radius, 2.0)];
                if top != foot {
                    over.push(Sprite::ring(rect, top, radius, 2.0).fading_down(1.0));
                }
                over
            }
            Self::Lit { edge, .. } => edge
                .map(|edge| Sprite::ring(rect, edge, radius, 2.0))
                .into_iter()
                .collect(),
            Self::Proud => vec![Sprite::inner_shadow(
                rect,
                tinted(TINT, BUTTON_LIGHT_ALPHA),
                radius,
                LINE_SIGMA,
                1.0,
            )],
            Self::Bead => vec![
                Sprite::shape(rect, [BEAD_LIGHT; 4], radius, 2.0).fading_down(1.0),
                Sprite::inner_shadow(rect, [BEAD_LIGHT; 4], radius, LINE_SIGMA, 1.0),
            ],
        }
    }
}
