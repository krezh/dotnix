//! The tabs and the close button along a panel's top.

use super::{
    blocks::{PILL_BASE_ALPHA, ROW_RADIUS},
    depth::{self, Depth},
    glass::{Glass, Tone},
    node::SEMIBOLD,
    paint::Painter,
    renderer::{Gpu, Sprite, inside},
    widget::tinted,
};
use crate::{
    bar::{
        DIVIDER_ALPHA, DIVIDER_GAP, DIVIDER_H, GLYPH_X, LABEL_GAP, LABEL_SIZE, TAB_GAP, TAB_GLYPH,
        TabStrip, VIEWS_ALPHA, VIEWS_BORDER_ALPHA, tab_list,
    },
    glyphs::Glyphs,
    math::color,
    stage::Panel,
    theme::{ACCENT, CRUST, OVERLAY2, SUBTEXT1, SURFACE1, TEXT},
    ui::{CONTROL_RADIUS, HEADER_H, STRIP_PAD},
};

#[derive(Clone, Copy)]
pub enum Action {
    Open(Panel),
    Close,
}

/// What a hover along the top covers: a tab, the close button, or the tabs as the list it slides
/// along.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Pane {
    Tab(Panel),
    Close,
    Tabs,
    /// The picked tab's glass.
    Picked,
}

pub struct Hit {
    pub rect: [f32; 4],
    pub action: Action,
    pub tip: &'static str,
}

pub struct Chrome<'a> {
    pub strip: &'a TabStrip,
    pub glyphs: &'a Glyphs,
    pub painter: &'a mut Painter,
    pub gpu: &'a Gpu,
    pub scale: f32,
    pub pointer: Option<(f32, f32)>,
    pub glass: &'a mut Glass<Pane>,
    /// A press holds what the pointer is on.
    pub held: bool,
}

impl Chrome<'_> {
    fn hovered(&self, rect: [f32; 4]) -> bool {
        self.pointer.is_some_and(|pointer| inside(rect, pointer))
    }

    /// With the strip's left at `x` and top at `y`, and the close button ending at `right.0`,
    /// `right.1` from there while the panel changes size.
    pub fn draw(&mut self, x: f32, y: f32, right: (f32, f32), out: &mut Vec<Sprite>) -> Vec<Hit> {
        let mut hits = Vec::new();
        self.glass.begin(self.pointer);
        let (places, width) = self.strip.places();
        let fan = self.strip.fan();
        let tabs = tab_list();
        let strip = [
            x - STRIP_PAD,
            y - STRIP_PAD,
            width + 2.0 * STRIP_PAD,
            HEADER_H + 2.0 * STRIP_PAD,
        ];
        let radius = ROW_RADIUS + STRIP_PAD;
        out.extend(Depth::Sunken.under(strip, radius));
        out.push(Sprite::shape(
            strip,
            tinted(CRUST, depth::TRACK_ALPHA),
            radius,
            2.0,
        ));
        out.extend(Depth::Sunken.over(strip, radius));
        let mut views = tabs
            .iter()
            .zip(&places)
            .filter(|(tab, _)| tab.view)
            .map(|(_, place)| *place);
        let first = views.next();
        if let (Some(first), Some(last)) = (first, views.next_back().or(first))
            && fan > 0.01
        {
            let group = [x + first.0, y, last.0 + last.1 - first.0, HEADER_H];
            out.push(Sprite::shape(group, tinted(ACCENT, VIEWS_ALPHA), ROW_RADIUS, 2.0).faded(fan));
            out.push(
                Sprite::ring(group, tinted(ACCENT, VIEWS_BORDER_ALPHA), ROW_RADIUS, 2.0).faded(fan),
            );
            out.push(
                Sprite::shape(
                    [
                        x + first.0 + first.1 + (TAB_GAP + fan * DIVIDER_GAP) / 2.0,
                        y + (HEADER_H - DIVIDER_H) / 2.0,
                        1.0,
                        DIVIDER_H,
                    ],
                    tinted(ACCENT, DIVIDER_ALPHA),
                    0.0,
                    2.0,
                )
                .faded(fan),
            );
        }
        let (pill_x, pill_w) = self.strip.pill();
        let pill = Sprite::shape(
            [x + pill_x, y, pill_w.max(0.0), HEADER_H],
            [0.0; 4],
            ROW_RADIUS,
            2.0,
        );
        let glazed = self
            .glass
            .glazed(Pane::Picked, pill, self.held, Tone::Chosen);
        let raised = Depth::Raised(tinted(SURFACE1, PILL_BASE_ALPHA));
        out.extend(raised.under(glazed.rect, ROW_RADIUS));
        out.push(glazed);
        out.extend(raised.over(glazed.rect, ROW_RADIUS));
        let in_views = tabs
            .iter()
            .find(|tab| tab.panel == self.strip.picked())
            .is_some_and(|tab| tab.view);
        for (index, (tab, (at, w))) in tabs.iter().zip(places).enumerate() {
            let selected = self.strip.picked() == tab.panel;
            let shown = if tab.view && tab.panel != Panel::Dashboard {
                fan
            } else {
                1.0
            };
            if w < 1.0 || shown < 0.01 {
                continue;
            }
            let rect = [x + at, y, w, HEADER_H];
            let clip = [rect[0], rect[1], rect[0] + w, rect[1] + HEADER_H];
            let first = out.len();
            let over = !selected && self.hovered(rect);
            let shape = Sprite::shape(rect, [0.0; 4], ROW_RADIUS, 2.0);
            let pane = Pane::Tab(tab.panel);
            let glass = self
                .glass
                .lit(pane, Some(Pane::Tabs), shape, over, self.held);
            let tint = match (selected, tab.view) {
                (true, true) => ACCENT,
                (true, false) => TEXT,
                (false, _) => OVERLAY2,
            };
            let key = format!("tab-{}", tab.panel.name());
            if let Some(path) = self.glyphs.get(&key) {
                self.painter.glyph_icon(
                    self.gpu,
                    path,
                    [
                        rect[0] + GLYPH_X,
                        y + (HEADER_H - TAB_GLYPH) / 2.0,
                        TAB_GLYPH,
                        TAB_GLYPH,
                    ],
                    color(tint),
                    self.scale,
                    out,
                );
            }
            let label = self.strip.label(index);
            if label > 0.01 {
                let line = self
                    .painter
                    .line(tab.title, LABEL_SIZE, SEMIBOLD, self.scale);
                let start = out.len();
                self.painter.text(
                    self.gpu,
                    &line,
                    (
                        rect[0] + GLYPH_X + TAB_GLYPH + LABEL_GAP,
                        y + (HEADER_H - LABEL_SIZE * 1.2) / 2.0,
                    ),
                    color(tint),
                    self.scale,
                    out,
                );
                for sprite in &mut out[start..] {
                    *sprite = sprite.faded(label);
                }
            }
            for sprite in &mut out[first..] {
                *sprite = sprite.within(clip).faded(shown);
            }
            if let Some(glass) = glass {
                out.insert(first, glass.faded(shown));
            }
            let target = if tab.panel == Panel::Dashboard && !in_views {
                self.strip.last_view()
            } else {
                tab.panel
            };
            hits.push(Hit {
                rect,
                action: Action::Open(target),
                tip: tab.title,
            });
        }
        let close = [right.0 + right.1 - HEADER_H, y, HEADER_H, HEADER_H];
        let rest = right.0 - HEADER_H;
        let hovered = self.hovered(close);
        let shape = Sprite::shape(close, [0.0; 4], CONTROL_RADIUS, 2.0);
        out.extend(self.glass.lit(Pane::Close, None, shape, hovered, self.held));
        let first = out.len();
        let line = self.painter.line("✕", 14.0, 500, self.scale);
        self.painter.text(
            self.gpu,
            &line,
            (
                rest + (HEADER_H - line.width) / 2.0,
                y + (HEADER_H - 14.0 * 1.2) / 2.0,
            ),
            color(if hovered {
                crate::theme::TEXT
            } else {
                SUBTEXT1
            }),
            self.scale,
            out,
        );
        for sprite in &mut out[first..] {
            *sprite = sprite.glided((0.0, 0.0), (right.1, 0.0), self.scale);
        }
        hits.push(Hit {
            rect: close,
            action: Action::Close,
            tip: "",
        });
        self.glass.finish();
        hits
    }
}
