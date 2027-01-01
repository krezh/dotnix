//! What molt's screens share: their frames, header, and the palette's shade of molt-core's colors.

use std::rc::Rc;

use molt_core::{build::Target, home::present::Tone, units::Hue};

use super::{
    inputs::{FOOTER_H, body_h},
    runtime::Molt,
    view::{Screen, View},
};
use crate::{
    components::card::{Look, Motion},
    features::PanelCx,
    panel::{
        Block, EmptyView, FrameView, Handler, HeaderLead, HeaderStatus, Mark, SharedString, Trail,
        TrailButton, Ui, Views, on,
    },
    theme::{
        BLUE, CRITICAL, GREEN, LAVENDER, MAROON, MAUVE, OVERLAY1, OVERLAY2, PEACH, PINK, RED,
        SAPPHIRE, SKY, TEAL, YELLOW,
    },
    ui::BLOCK_GAP,
    units::capitalise,
};

const LEAD: f32 = 36.0;

pub(super) fn frame(id: String, min_height: Option<f32>) -> FrameView {
    FrameView {
        motion: Motion::Appear,
        min_height,
        ..FrameView::new(id, Look::Raised { urgent: false })
    }
}

/// What a screen shows in place of its whole body, centred in the room that has.
pub(super) fn instead(view: EmptyView) -> Vec<Block> {
    vec![Block::Empty(EmptyView {
        height: Some(body_h() + BLOCK_GAP + FOOTER_H),
        ..view
    })]
}

fn said(glyph: &str, title: &str, text: String, p: &PanelCx<'_>) -> Vec<Block> {
    instead(EmptyView {
        min_width: None,
        glyph: p.glyph(glyph),
        tint: None,
        title: title.into(),
        text: text.into(),
        action: None,
        height: None,
    })
}

/// A screen whose content is still on its way.
pub(super) fn reading(glyph: &str, title: &str, p: &PanelCx<'_>) -> Vec<Block> {
    said(glyph, title, String::new(), p)
}

/// A screen whose content could not be had, and why.
pub(super) fn cannot(glyph: &str, title: &str, error: &str, p: &PanelCx<'_>) -> Vec<Block> {
    said(glyph, title, capitalise(error), p)
}

pub(super) const fn target_glyph(target: Target) -> &'static str {
    match target {
        Target::NixOs => "molt-nixos",
        Target::HomeManager => "molt-home-manager",
    }
}

/// What a screen's header starts with: its glyph, or `letter` without one, in `tint` beside its
/// title.
pub(super) fn lead(
    p: &PanelCx<'_>,
    (glyph, letter): (&str, &'static str),
    tint: u32,
    overline: impl Into<SharedString>,
    title: impl Into<SharedString>,
) -> HeaderLead {
    HeaderLead {
        mark: Some(
            p.glyph(glyph)
                .map_or(Mark::Letter(letter.into(), tint), |path| {
                    Mark::Glyph(path, tint)
                }),
        ),
        size: LEAD,
        overline: overline.into(),
        after: Vec::new(),
        title: title.into(),
        detail: SharedString::default(),
        title_size: None,
        title_color: None,
        on_click: None,
        on_point: None,
    }
}

/// The header of a build opened from History, and a way back there.
pub(super) fn read_only(lead: HeaderLead, p: &PanelCx<'_>) -> Views {
    let back = p.on_local::<Molt>(|_, view: &mut View| view.open(Screen::History));
    Views {
        status: Some(HeaderStatus {
            text: "Read-only".into(),
            figure: None,
            color: OVERLAY2,
            busy: false,
        }),
        ..views(Some(lead), Some(back), p)
    }
}

/// Copies what `text` gives once it is clicked.
pub(super) fn copy(label: impl Into<SharedString>, text: impl Fn() -> String + 'static) -> Trail {
    Trail::Button(TrailButton {
        label: Some(label.into()),
        glyph: None,
        turned: false,
        tint: None,
        on_click: on(move |_| crate::copy::text(text())),
    })
}

pub(super) fn tone(tone: Tone) -> u32 {
    match tone {
        Tone::Neutral | Tone::Muted => OVERLAY2,
        Tone::Success => GREEN,
        Tone::Attention => YELLOW,
        Tone::Error => CRITICAL,
    }
}

/// A screen's header: its lead, and a way back to Home for a tool.
pub(super) fn views(lead: Option<HeaderLead>, back: Option<Handler>, _: &PanelCx<'_>) -> Views {
    Views {
        lead,
        tabs: Vec::new(),
        selected: 0,
        on_select: Rc::new(|_, _| {}),
        picks: Vec::new(),
        segments: None,
        field: None,
        buttons: Vec::new(),
        icons: Vec::new(),
        passing: None,
        back,
        status: None,
        centered: false,
    }
}

/// Closes the panel to open again where it was.
pub(super) fn minimize(p: &PanelCx<'_>) -> Handler {
    let keep = p.on_local::<Molt>(|_, view: &mut View| view.minimized = true);
    Rc::new(move |ui: &mut dyn Ui| {
        keep(ui);
        ui.collapse();
    })
}

/// The palette's shade of a color molt-core names.
pub(super) const fn hue(hue: Hue) -> u32 {
    match hue {
        Hue::Green => GREEN,
        Hue::Red => RED,
        Hue::Blue => BLUE,
        Hue::Yellow => YELLOW,
        Hue::Sapphire => SAPPHIRE,
        Hue::Mauve => MAUVE,
        Hue::Peach => PEACH,
        Hue::Pink => PINK,
        Hue::Sky => SKY,
        Hue::Teal => TEAL,
        Hue::Lavender => LAVENDER,
        Hue::Maroon => MAROON,
        Hue::Overlay => OVERLAY1,
    }
}
