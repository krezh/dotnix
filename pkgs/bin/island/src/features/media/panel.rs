use super::{
    Media,
    motion::{Motion, tint_of},
    mpris::{Control, Players, Track},
    spectrum::PANEL_BARS,
};
use crate::{
    components::{
        player::{Cover, Leaving, PlayerTab, PlayerView, Stopped, Toggle},
        slider::{Bars, Slider},
    },
    features::PanelCx,
    panel::{Block, Header, PanelView},
    units,
};

fn clock(seconds: f64) -> String {
    let seconds = seconds.max(0.0) as u64;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// A single's album is named after its one track.
fn album(track: &Track) -> String {
    if !track.album.is_empty() && track.album == track.title {
        format!("{} · Single", track.album)
    } else {
        track.album.clone()
    }
}

/// The artist, and once the card folds into its row, the player too.
fn detail(track: &Track, folded: bool) -> String {
    match (track.artist.is_empty(), folded) {
        (true, true) => track.identity.clone(),
        (false, true) => format!("{} · {}", track.artist, track.identity),
        _ => track.artist.clone(),
    }
}

fn cover(art: Option<std::path::PathBuf>, live: bool, p: &PanelCx<'_>) -> Cover {
    Cover {
        art,
        glyph: p.glyph(if live { "stream" } else { "tab-media" }),
    }
}

impl Media {
    fn player_view(
        &self,
        players: &Players,
        track: &Track,
        motion: Option<&Motion>,
        p: &PanelCx<'_>,
    ) -> PlayerView {
        let glyph = |key: &str| p.glyph(key);
        let tint = motion.map_or_else(|| tint_of(track), Motion::tint);
        let fallback = Motion::default();
        let motion = motion.unwrap_or(&fallback);
        let folded = players.current().is_none();
        let position = track.position_now();
        let live = track.length.is_none();
        let levels = if track.playing && !folded {
            self.levels().into_iter().map(f32::sqrt).collect()
        } else {
            vec![0.0; PANEL_BARS]
        };
        let value = track
            .length
            .map_or(0.0, |length| (position / length.max(1.0)) as f32)
            + motion.head();
        let pointer = track.length.and_then(|length| {
            motion.pointer.map(|at| {
                (
                    at,
                    clock(length * f64::from(at)).into(),
                    motion.bubble(),
                )
            })
        });
        let seek = Slider {
            value: value.clamp(0.0, 1.0),
            color: tint,
            signal: None,
            on_change: track.length.map(|length| {
                p.slider(move |media: &Media, value| {
                    media.send(Control::Seek(length * f64::from(value)))
                })
            }),
            label: None,
            thin: false,
            bars: Some(Bars {
                levels,
                unlit: motion.live(),
                pointer,
                on_point: track.length.map(|_| {
                    p.on_point::<Media>(|_, motion: &mut Motion, at| {
                        motion.point(
                            at.filter(|(x, y)| x.abs() <= 0.5 && y.abs() <= 0.5)
                                .map(|(x, _)| x + 0.5),
                        );
                    })
                }),
            }),
        };
        let shown: Vec<&Track> = players.live().collect();
        let buses: Vec<String> = shown.iter().map(|track| track.player.clone()).collect();
        let shuffle = track.shuffle.map(|on| Toggle {
            glyph: glyph("shuffle"),
            on: motion.shuffle(),
            corner: None,
            label: "Shuffle".into(),
            on_click: p.call(move |media: &Media| media.send(Control::Shuffle(!on))),
        });
        let repeat = track.repeat.map(|repeat| Toggle {
            glyph: glyph("repeat"),
            on: motion.repeat(),
            corner: Some(("1".into(), motion.one())),
            label: "Repeat".into(),
            on_click: p.call(move |media: &Media| media.send(Control::Repeat(repeat.next()))),
        });
        let skip = |dir: f32, control: Control| {
            p.on_local::<Media>(move |media, motion: &mut Motion| {
                motion.skip = dir;
                media.send(control.clone());
            })
        };
        let stopped = players
            .stopped()
            .filter(|other| other.player != track.player)
            .map(|other| Self::stopped(other, p))
            .collect();
        PlayerView {
            cover: cover(track.art.clone(), live, p),
            tint,
            title: track.title.clone().into(),
            artist: detail(track, folded).into(),
            album: album(track).into(),
            leaving: motion.leaving.as_ref().map(|left| Leaving {
                cover: cover(left.art.clone(), left.live, p),
                title: left.title.clone().into(),
                artist: left.artist.clone().into(),
                album: if !left.album.is_empty() && left.album == left.title {
                    format!("{} · Single", left.album)
                } else {
                    left.album.clone()
                }
                .into(),
            }),
            swap: motion.swap(),
            dir: motion.dir,
            lit: motion.lit(),
            paused: motion.paused(),
            live: motion.live(),
            source: track.identity.clone().into(),
            followed: shown
                .iter()
                .position(|other| other.player == track.player)
                .unwrap_or_default(),
            players: shown
                .iter()
                .map(|other| PlayerTab {
                    name: other.identity.clone().into(),
                    lit: motion.dot(&other.player),
                })
                .collect(),
            on_follow: Some(p.pick(move |media: &Media, index| {
                if let Some(bus) = buses.get(index) {
                    media.send(Control::Follow(bus.clone()));
                }
            })),
            seek,
            start: if live { String::new() } else { clock(position) }.into(),
            end: match track.length {
                Some(length) => clock(length),
                None => format!("Listening for {}", units::running(position as u64)),
            }
            .into(),
            badge: if live { "Live" } else { "" }.into(),
            previous: glyph("previous"),
            next: glyph("next"),
            on_play: if folded {
                let bus = track.player.clone();
                p.call(move |media: &Media| media.send(Control::Resume(bus.clone())))
            } else {
                p.call(|media: &Media| media.send(Control::PlayPause))
            },
            on_previous: track
                .can_previous
                .then(|| skip(-1.0, Control::Previous)),
            on_next: track.can_next.then(|| skip(1.0, Control::Next)),
            shuffle,
            repeat,
            fold: motion.fold(),
            caption: "Nothing playing · pick up where you left off".into(),
            stopped,
        }
    }

    fn stopped(track: &Track, p: &PanelCx<'_>) -> Stopped {
        let bus = track.player.clone();
        Stopped {
            id: format!("stopped-{}", track.player).into(),
            cover: cover(track.art.clone(), track.length.is_none(), p),
            tint: tint_of(track),
            title: track.title.clone().into(),
            detail: detail(track, true).into(),
            play: p.glyph("play"),
            on_play: p.call(move |media: &Media| media.send(Control::Resume(bus.clone()))),
        }
    }

    pub(super) fn panel_view(&self, players: &Players, p: &PanelCx<'_>) -> Option<PanelView> {
        let motion = p.local::<Motion>();
        let shown = motion.map_or_else(
            || players.current().or_else(|| players.stopped().next()),
            |motion| motion.shown(players),
        );
        let block = match shown {
            Some(track) => Block::Player(self.player_view(players, track, motion, p)),
            None => Block::empty(
                p.glyph("tab-media"),
                "Nothing playing",
                "What plays in any player shows here.",
            ),
        };
        Some(PanelView {
            scroll: false,
            header: Header::Tabs,
            blocks: vec![block],
        })
    }
}
