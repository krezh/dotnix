use super::{
    Media,
    mpris::{Control, Track},
    spectrum,
};
use crate::{
    bar::{self, GLYPH, ICON_GAP},
    bar_widget::{BarWidget, Part},
    features::{Surface, WidgetCx},
    theme::{ACCENT, GREEN, MAUVE, OVERLAY2, PINK},
    tooltip::{Row, Tooltip},
};

const MEDIA_W: f32 = 180.0;
const SPECTRUM_W: f32 = 3.0;
const SPECTRUM_GAP: f32 = 2.0;
const SPECTRUM_H: f32 = 16.0;
pub(super) const MEDIA: &str = "media";
pub(super) const VISUALIZER: &str = "visualizer";

fn playing(track: Option<&Track>) -> bool {
    track.is_some_and(|track| track.playing)
}

fn tip(track: Option<&Track>, w: &WidgetCx<'_>) -> Tooltip {
    let Some(track) = track else {
        return Tooltip::named("Media")
            .glyph(w.glyph("play"), OVERLAY2)
            .pill("Nothing playing", OVERLAY2);
    };
    let (glyph, status, color) = if track.stopped {
        ("pause", "Stopped", OVERLAY2)
    } else if track.playing {
        ("play", "Playing", GREEN)
    } else {
        ("pause", "Paused", OVERLAY2)
    };
    let credits = [
        ("Artist", MAUVE, &track.artist),
        ("Album", PINK, &track.album),
    ];
    let mut rows: Vec<Row> = credits
        .into_iter()
        .filter(|(_, _, name)| !name.is_empty())
        .map(|(label, color, name)| Row::new(label, color, name.clone()))
        .collect();
    // The player stands at the end of the first row, or alone when nothing else is known.
    if rows.is_empty() {
        rows.push(Row::new("Player", GREEN, track.identity.clone()));
    } else {
        let first = rows.remove(0).figure(track.identity.clone(), GREEN);
        rows.insert(0, first);
    }
    Tooltip::named(track.title.clone())
        .glyph(w.glyph(glyph), color)
        .pill(status, color)
        .rows(rows)
}

impl Media {
    /// Without a track it rests in the bar as a dimmed play icon. With one, it shows its title
    /// scrolling beside the icon in a droplet of its own.
    fn now_playing(track: Option<&Track>, w: &WidgetCx<'_>) -> BarWidget {
        let glyph = w.glyph(if track.is_some_and(|track| track.playing) {
            "pause"
        } else {
            "play"
        });
        let tint = if track.is_some() { ACCENT } else { OVERLAY2 };
        let slot = MEDIA_W - 2.0 * w.padding() - GLYPH - ICON_GAP;
        let widget = w
            .compact()
            .tooltip(tip(track, w))
            .parts(glyph.map(|path| Part::glyph(path, tint).fixed()))
            .parts(track.map(|track| Part::marquee(track.title.clone(), slot)))
            .on_click(w.toggle(Self::panel_handle()))
            .on_middle(w.call(|media: &Media| media.send(Control::PlayPause)));
        if track.is_some() {
            widget.width(MEDIA_W).start().droplet()
        } else {
            widget
        }
    }

    fn spectrum(w: &WidgetCx<'_>) -> BarWidget {
        let level = |index: usize| w.live().get(index).copied().unwrap_or(0.0);
        w.base()
            .gap(SPECTRUM_GAP)
            .parts((0..spectrum::BARS).map(|index| Part::Pill {
                width: SPECTRUM_W,
                height: SPECTRUM_W.max(SPECTRUM_H * level(index)),
                color: ACCENT,
            }))
            .on_click(w.toggle(Self::panel_handle()))
    }
}

pub(super) fn present(widget: &str, track: Option<&Track>) -> bool {
    match widget {
        VISUALIZER => playing(track),
        _ => track.is_some(),
    }
}

pub(super) fn rest_width(widget: &str, spacing: f32) -> f32 {
    match widget {
        MEDIA => GLYPH + 2.0 * bar::half(spacing),
        _ => 0.0,
    }
}

pub(super) fn widget(widget: &str, track: Option<&Track>, w: &WidgetCx<'_>) -> Option<BarWidget> {
    match widget {
        VISUALIZER => track
            .filter(|track| track.playing)
            .map(|track| Media::spectrum(w).tooltip(tip(Some(track), w))),
        _ => Some(Media::now_playing(track, w)),
    }
}

pub(super) fn glow<'a>(track: Option<&Track>, live: &'a [f32]) -> Option<&'a [f32]> {
    playing(track).then_some(live)
}
