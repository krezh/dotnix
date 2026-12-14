//! How the bars look, as the running island tells it, for what shows in their place, such as the
//! lock screen growing out of them.

use std::sync::mpsc;

use futures::{
    StreamExt,
    channel::{
        mpsc::{UnboundedReceiver, UnboundedSender, unbounded},
        oneshot,
    },
};
use serde::{Deserialize, Serialize};
use tracing::{debug, warn};
use zbus::{
    Connection, MatchRule, Message, block_on, interface, message::Type,
    object_server::InterfaceRef, object_server::SignalEmitter,
};

use crate::{
    control::{self, Report},
    dbus::{follow, session_with_timeout, uncached},
    profile, supervisor,
    wm::{Monitor, Place, Window},
};

pub const PATH: &str = "/io/github/krezh/Island/Bars";
const INTERFACE: &str = "io.github.krezh.Island.Bars";
const CHANGED: &str = "Changed";

/// One thing a widget shows, which can be drawn again at any size.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Ink {
    Glyph {
        path: String,
        color: u32,
    },
    Text {
        text: String,
        size: f32,
        weight: u16,
        color: u32,
        /// Since when it has been scrolling round, in seconds as [`crate::time::monotonic_at`]
        /// tells it, being too long for its place.
        #[serde(default)]
        scrolling: Option<f64>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Piece {
    pub rect: [f32; 4],
    pub ink: Ink,
}

impl Piece {
    pub fn moved(&self, x: f32, y: f32) -> Self {
        let [left, top, width, height] = self.rect;
        Self {
            rect: [left + x, top + y, width, height],
            ink: self.ink.clone(),
        }
    }
}

/// A widget where it stands on its output.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Part {
    pub widget: String,
    pub rect: [f32; 4],
    pub pieces: Vec<Piece>,
}

/// Everything the bar shows on its glass, blue first and premultiplied.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Shot {
    /// Where it belongs on the output.
    pub rect: [f32; 4],
    pub size: [u32; 2],
    #[serde(skip)]
    pub pixels: Vec<u8>,
}

/// One bar, in logical pixels from its output's top left.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Portrait {
    pub output: String,
    pub focused: bool,
    /// Where the windows on show are.
    pub windows: Vec<[f32; 4]>,
    /// Off while a fullscreen window covers it.
    pub shown: bool,
    pub body: [f32; 4],
    pub corner: (f32, f32),
    pub opacity: f32,
    pub border: f32,
    pub shadow: f32,
    /// Droplets out beside it.
    pub drops: Vec<[f32; 4]>,
    pub parts: Vec<Part>,
    pub shot: Option<Shot>,
}

/// What a portrait is for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Wanted {
    /// With a picture of what each bar shows.
    pub picture: bool,
    /// As each bar will be, closed, once it has come to rest.
    pub rested: bool,
}

/// Asks for every bar's portrait.
pub struct Sitting {
    pub wanted: Wanted,
    pub answer: oneshot::Sender<Vec<Portrait>>,
}

/// Where the windows `monitor` shows are, of all `windows`.
pub fn showing(monitor: &Monitor, windows: &[Window]) -> Vec<[f32; 4]> {
    windows
        .iter()
        .filter(|window| window.monitor == monitor.name)
        .filter(|window| match &window.place {
            Place::Workspace { id, .. } => monitor.active.as_ref() == Some(id),
            Place::Special(name) => monitor
                .specials
                .iter()
                .any(|special| special.open && special.name == *name),
        })
        .map(|window| [window.x, window.y, window.width, window.height].map(|side| side as f32))
        .collect()
}

struct Bars {
    sittings: UnboundedSender<Sitting>,
}

#[interface(name = "io.github.krezh.Island.Bars")]
impl Bars {
    /// Every bar as JSON, and the pixels of each one's picture, in the same order.
    async fn look(&self, picture: bool, rested: bool) -> (String, Vec<Vec<u8>>) {
        let (answer, answered) = oneshot::channel();
        let asked = self.sittings.unbounded_send(Sitting {
            wanted: Wanted { picture, rested },
            answer,
        });
        let mut portraits = match asked {
            Ok(()) => answered.await.unwrap_or_default(),
            Err(_) => Vec::new(),
        };
        let pixels = portraits
            .iter_mut()
            .map(|portrait| {
                let shot = portrait.shot.as_mut();
                shot.map_or_else(Vec::new, |shot| std::mem::take(&mut shot.pixels))
            })
            .collect();
        (
            serde_json::to_string(&portraits).unwrap_or_default(),
            pixels,
        )
    }

    /// A feature the bars show changed.
    #[zbus(signal)]
    async fn changed(emitter: &SignalEmitter<'_>, feature: &str) -> zbus::Result<()>;
}

/// Answers for the bars on `connection`, handing on each sitting and telling of every feature
/// named on the sender it gives back.
pub fn serve(
    connection: &Connection,
) -> Result<(UnboundedReceiver<Sitting>, UnboundedSender<&'static str>), String> {
    let (sittings, asked) = unbounded();
    let (changes, mut changed) = unbounded::<&'static str>();
    let bars: InterfaceRef<Bars> = block_on(async {
        let server = connection.object_server();
        server.at(PATH, Bars { sittings }).await?;
        server.interface(PATH).await
    })
    .map_err(|error: zbus::Error| format!("cannot serve the bars: {error}"))?;
    supervisor::spawn("island-bars", move || {
        block_on(async {
            while let Some(feature) = changed.next().await {
                if let Err(error) = Bars::changed(bars.signal_emitter(), feature).await {
                    warn!(feature, "cannot tell of a change: {error}");
                }
            }
        });
    });
    Ok((asked, changes))
}

/// The running island, as its bars are asked about.
pub struct Sitter {
    connection: Connection,
    /// The real island's name or a preview's.
    island: &'static str,
}

impl Sitter {
    /// The island running, a preview asking a preview first; `None` with none.
    pub fn find() -> Option<Self> {
        let names = match profile::preview() {
            true => &[profile::PREVIEW_NAME, profile::INSTANCES[0]][..],
            false => &profile::INSTANCES[..1],
        };
        let island = names
            .iter()
            .copied()
            .find(|name| crate::dbus::held(&[name]))?;
        let connection = block_on(session_with_timeout()).ok()?;
        Some(Self { connection, island })
    }

    /// How every bar looks; nothing if island does not answer.
    pub fn look(&self, wanted: Wanted) -> Vec<Portrait> {
        let answer = block_on(async {
            let proxy = uncached(&self.connection, self.island, PATH, INTERFACE).await?;
            proxy
                .call::<_, _, (String, Vec<Vec<u8>>)>("Look", &(wanted.picture, wanted.rested))
                .await
        });
        let (portraits, pixels) = match answer {
            Ok(answer) => answer,
            Err(error) => {
                warn!("island does not say how it looks: {error}");
                return Vec::new();
            }
        };
        let mut portraits: Vec<Portrait> = serde_json::from_str(&portraits).unwrap_or_default();
        for (portrait, pixels) in portraits.iter_mut().zip(pixels) {
            portrait.shot = portrait.shot.take().and_then(|shot| {
                let [width, height] = shot.size;
                let whole = pixels.len() == (width * height * 4) as usize && !pixels.is_empty();
                whole.then_some(Shot { pixels, ..shot })
            });
        }
        debug!(bars = portraits.len(), "island said how it looks");
        portraits
    }

    /// What it answers `args` with, as it would `island ctl`; `None` if it does not.
    pub fn ask(&self, args: &[&str]) -> Option<Report> {
        let args: Vec<String> = args.iter().map(|arg| (*arg).to_owned()).collect();
        control::ask(&self.connection, self.island, &args).ok()
    }

    /// Sends word whenever something the bars show changes.
    pub fn follow(&self, changed: mpsc::Sender<()>) -> zbus::Result<()> {
        let rule = MatchRule::builder()
            .msg_type(Type::Signal)
            .sender(self.island)
            .interface(INTERFACE)
            .member(CHANGED)
            .build()?;
        follow("island-bars", &self.connection, rule, move |_: &Message| {
            changed.send(()).is_ok()
        })
    }
}

#[cfg(test)]
#[path = "portrait_test.rs"]
mod tests;
