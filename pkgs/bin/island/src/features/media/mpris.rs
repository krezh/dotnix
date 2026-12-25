use std::{
    cmp::Reverse,
    collections::{HashMap, HashSet},
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    net::{IpAddr, ToSocketAddrs},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    sync::{
        LazyLock, Mutex,
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::{Duration, Instant, SystemTime},
};

use futures::future::{join, join_all, join4};
use zbus::{
    Connection, MatchRule, ObjectPath, OwnedObjectPath, OwnedVariant, Variant, block_on,
    fdo::DBusProxy, message::Type,
};

use tracing::{debug, info, trace, warn};

use crate::{
    dbus::{follow, session_with_timeout, uncached},
    features::Feed,
    paths, picture,
    supervisor::{self, Ended},
    sync::lock,
    uri,
};

const PREFIX: &str = "org.mpris.MediaPlayer2.";
const PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
const QUIET: Duration = Duration::from_millis(50);
const MAX_BATCH: Duration = Duration::from_secs(1);
const KEPT_ART: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Repeat {
    Off,
    All,
    One,
}

impl Repeat {
    fn read(status: &str) -> Option<Self> {
        match status {
            "None" => Some(Self::Off),
            "Playlist" => Some(Self::All),
            "Track" => Some(Self::One),
            _ => None,
        }
    }

    fn word(self) -> &'static str {
        match self {
            Self::Off => "None",
            Self::All => "Playlist",
            Self::One => "Track",
        }
    }

    /// Off, then all, then one, then off again.
    pub fn next(self) -> Self {
        match self {
            Self::Off => Self::All,
            Self::All => Self::One,
            Self::One => Self::Off,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub player: String,
    pub identity: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub art: Option<PathBuf>,
    /// The palette's color the art shows most of.
    pub tint: Option<u32>,
    pub length: Option<f64>,
    pub position: f64,
    pub playing: bool,
    /// The player stopped or let go of its track; this is the last one it had.
    pub stopped: bool,
    /// `None` when the player cannot shuffle.
    pub shuffle: Option<bool>,
    /// `None` when the player cannot repeat.
    pub repeat: Option<Repeat>,
    pub can_next: bool,
    pub can_previous: bool,
    pub read_at: Instant,
    track_id: Option<String>,
    art_url: Option<String>,
}

/// Every player with a track, and the one island follows: the one playing, or the one picked.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Players {
    pub all: Vec<Track>,
    followed: Option<usize>,
}

impl Players {
    /// What island follows; `None` while every player is stopped.
    pub fn current(&self) -> Option<&Track> {
        self.all.get(self.followed?)
    }

    /// The players with a track now, which the panel can switch between.
    pub fn live(&self) -> impl Iterator<Item = &Track> {
        self.all.iter().filter(|track| !track.stopped)
    }

    /// The players stopped, each with its last track.
    pub fn stopped(&self) -> impl Iterator<Item = &Track> {
        self.all.iter().filter(|track| track.stopped)
    }

    fn same(&self, other: &Players) -> bool {
        self.followed == other.followed
            && self.all.len() == other.all.len()
            && self.all.iter().zip(&other.all).all(|(a, b)| a.same(b))
    }
}

#[cfg(test)]
impl Track {
    pub fn sample(player: &str, title: &str, playing: bool, length: Option<f64>) -> Self {
        Self {
            player: player.to_owned(),
            identity: player.to_owned(),
            title: title.to_owned(),
            artist: "Artist".to_owned(),
            album: "Album".to_owned(),
            art: None,
            tint: Some(crate::theme::PEACH),
            length,
            position: 10.0,
            playing,
            stopped: false,
            shuffle: Some(false),
            repeat: Some(Repeat::Off),
            can_next: true,
            can_previous: true,
            read_at: Instant::now(),
            track_id: None,
            art_url: None,
        }
    }
}

#[cfg(test)]
impl Players {
    pub fn sample(all: Vec<Track>, followed: Option<usize>) -> Self {
        Self { all, followed }
    }
}

impl Track {
    pub fn position_now(&self) -> f64 {
        let elapsed = if self.playing {
            self.read_at.elapsed().as_secs_f64()
        } else {
            0.0
        };
        let position = self.position + elapsed;
        self.length.map_or(position, |length| position.min(length))
    }

    fn same(&self, other: &Track) -> bool {
        Track {
            read_at: other.read_at,
            position: other.position,
            ..self.clone()
        } == *other
            && (self.position_now() - other.position_now()).abs() < 2.0
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Control {
    PlayPause,
    Next,
    Previous,
    Seek(f64),
    Shuffle(bool),
    Repeat(Repeat),
    /// Follows the player on this bus name until another starts playing.
    Follow(String),
    /// Plays the stopped player on this bus name again, and follows it.
    Resume(String),
}

enum Event {
    Changed,
    Control(Control),
}

#[derive(Clone)]
pub struct Player {
    sender: Sender<Control>,
}

impl Player {
    pub fn send(&self, control: Control) {
        let _ = self.sender.send(control);
    }
}

fn text(metadata: &HashMap<String, OwnedVariant>, key: &str) -> String {
    metadata
        .get(key)
        .and_then(|value| match &**value {
            Variant::Str(text) => Some(text.to_string()),
            Variant::Array(items) => {
                let joined: Vec<String> = items
                    .iter()
                    .filter_map(|item| match item {
                        Variant::Str(text) => Some(text.to_string()),
                        _ => None,
                    })
                    .collect();
                Some(joined.join(", "))
            }
            _ => None,
        })
        .unwrap_or_default()
}

fn micros(metadata: &HashMap<String, OwnedVariant>, key: &str) -> Option<f64> {
    metadata.get(key).and_then(|value| match &**value {
        Variant::I64(micros) => Some(*micros as f64 / 1e6),
        Variant::U64(micros) => Some(*micros as f64 / 1e6),
        _ => None,
    })
}

fn art_dir() -> Option<PathBuf> {
    paths::cache().map(|cache| cache.join("art"))
}

/// All but the newest `kept`.
fn oldest(mut files: Vec<(SystemTime, PathBuf)>, kept: usize) -> Vec<PathBuf> {
    files.sort_by_key(|(at, _)| Reverse(*at));
    files.into_iter().skip(kept).map(|(_, path)| path).collect()
}

fn prune_art() {
    let Some(entries) = art_dir().and_then(|dir| fs::read_dir(dir).ok()) else {
        return;
    };
    let files = entries
        .flatten()
        .filter_map(|entry| Some((entry.metadata().ok()?.modified().ok()?, entry.path())))
        .collect();
    for path in oldest(files, KEPT_ART) {
        let _ = fs::remove_file(path);
    }
}

const ART_AGAIN: Duration = Duration::from_secs(60);
const MOST_HOPS: usize = 5;

/// An `http` one not cached yet is downloaded in the background, and `changed` hears when it is in.
fn art(url: &str, changed: &Sender<Event>) -> Option<PathBuf> {
    static STARTED: Mutex<Option<HashSet<PathBuf>>> = Mutex::new(None);

    if url.starts_with("file://") {
        return uri::local_path(url);
    }
    if !fetchable(url) {
        return None;
    }
    let mut hasher = DefaultHasher::new();
    url.hash(&mut hasher);
    let dir = art_dir()?;
    let path = dir.join(format!("{:016x}", hasher.finish()));
    if path.exists() {
        return Some(path);
    }
    let fresh = lock(&STARTED).get_or_insert_default().insert(path.clone());
    if fresh {
        let (url, changed) = (url.to_owned(), changed.clone());
        supervisor::spawn("island-media-art", move || {
            if download(&url, &dir, &path).is_some() {
                let _ = changed.send(Event::Changed);
            } else {
                debug!(url, "cannot download the album art");
                thread::sleep(ART_AGAIN);
                lock(&STARTED).get_or_insert_default().remove(&path);
            }
        });
    }
    None
}

/// An `http(s)` address off this machine: a player names the art, so it must not be able to
/// point island at services listening only locally.
fn fetchable(url: &str) -> bool {
    host(url).is_some_and(|host| {
        let host = host.trim_end_matches('.');
        let local = host == "localhost"
            || host.ends_with(".localhost")
            || host.parse().is_ok_and(|ip| is_here(&ip));
        !host.is_empty() && !local
    })
}

fn is_here(ip: &IpAddr) -> bool {
    let ip = ip.to_canonical();
    ip.is_loopback() || ip.is_unspecified()
}

fn leads_here(url: &str) -> bool {
    host(url)
        .and_then(|host| (host, 443).to_socket_addrs().ok())
        .is_none_or(|mut found| found.any(|found| is_here(&found.ip())))
}

fn host(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    if !matches!(scheme.to_ascii_lowercase().as_str(), "http" | "https") {
        return None;
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);
    let host = match host.strip_prefix('[') {
        Some(bracketed) => bracketed.split(']').next().unwrap_or_default(),
        None => host.rsplit_once(':').map_or(host, |(host, _)| host),
    };
    Some(host.to_ascii_lowercase())
}

fn led_on(url: &str, to: &str) -> Option<String> {
    if to.split(['/', '?', '#']).next()?.contains(':') {
        return Some(to.to_owned());
    }
    let (scheme, rest) = url.split_once("://")?;
    if to.starts_with("//") {
        return Some(format!("{scheme}:{to}"));
    }
    let from = rest.split(['?', '#']).next()?;
    let (authority, path) = from.split_once('/').unwrap_or((from, ""));
    if to.starts_with('/') {
        return Some(format!("{scheme}://{authority}{to}"));
    }
    if to.is_empty() || to.starts_with(['?', '#']) {
        return Some(format!("{scheme}://{authority}/{path}{to}"));
    }
    let (steps, query) = to.split_at(to.find(['?', '#']).unwrap_or(to.len()));
    let mut folders: Vec<&str> = path
        .rsplit_once('/')
        .map_or_else(Vec::new, |(folder, _)| folder.split('/').collect());
    for step in steps.split('/') {
        match step {
            "." => {}
            ".." => {
                folders.pop();
            }
            _ => folders.push(step),
        }
    }
    Some(format!(
        "{scheme}://{authority}/{}{query}",
        folders.join("/")
    ))
}

fn download(url: &str, dir: &Path, path: &Path) -> Option<()> {
    /// Kept, so its connections are reused across tracks from the same place.
    static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| {
        ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(10)))
            .max_redirects(0)
            .build()
            .into()
    });
    std::fs::create_dir_all(dir).ok()?;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)).ok()?;
    let mut url = url.to_owned();
    let mut hops = 0;
    let response = loop {
        if !fetchable(&url) || leads_here(&url) {
            return None;
        }
        let response = AGENT.get(&url).call().ok()?;
        if !response.status().is_redirection() {
            break response;
        }
        hops += 1;
        if hops > MOST_HOPS {
            return None;
        }
        let to = response.headers().get("location")?.to_str().ok()?;
        url = led_on(&url, to)?;
    };
    let bytes = response
        .into_body()
        .with_config()
        .limit(16 * 1024 * 1024)
        .read_to_vec()
        .ok()?;
    let partial = path.with_extension("part");
    std::fs::write(&partial, bytes).ok()?;
    std::fs::rename(&partial, path).ok()
}

async fn read(connection: &Connection, player: &str) -> Option<Track> {
    let proxy = uncached(connection, player.to_owned(), PATH, PLAYER)
        .await
        .ok()?;
    let ((status, metadata, position, identity), (shuffle, repeat, can_next, can_previous)) = join(
        join4(
            proxy.get_property::<String>("PlaybackStatus"),
            proxy.get_property::<HashMap<String, OwnedVariant>>("Metadata"),
            proxy.get_property::<i64>("Position"),
            identity(connection, player),
        ),
        join4(
            proxy.get_property::<bool>("Shuffle"),
            proxy.get_property::<String>("LoopStatus"),
            proxy.get_property::<bool>("CanGoNext"),
            proxy.get_property::<bool>("CanGoPrevious"),
        ),
    )
    .await;
    let status = status.ok()?;
    let metadata = metadata.unwrap_or_default();
    let position = position.map_or(0.0, |micros| micros as f64 / 1e6);
    let identity = identity.unwrap_or_else(|| player.trim_start_matches(PREFIX).to_owned());
    let track_id = metadata
        .get("mpris:trackid")
        .and_then(|value| match &**value {
            Variant::ObjectPath(path) => Some(path.to_string()),
            Variant::Str(path) => Some(path.to_string()),
            _ => None,
        });
    let title = text(&metadata, "xesam:title");
    Some(Track {
        player: player.to_owned(),
        identity,
        stopped: status == "Stopped" || title.is_empty(),
        title,
        artist: text(&metadata, "xesam:artist"),
        album: text(&metadata, "xesam:album"),
        art: None,
        tint: None,
        art_url: Some(text(&metadata, "mpris:artUrl")).filter(|url| !url.is_empty()),
        length: micros(&metadata, "mpris:length").filter(|length| *length > 0.0),
        position,
        playing: status == "Playing",
        shuffle: shuffle.ok(),
        repeat: repeat.ok().as_deref().and_then(Repeat::read),
        can_next: can_next.unwrap_or(true),
        can_previous: can_previous.unwrap_or(true),
        read_at: Instant::now(),
        track_id,
    })
}

async fn identity(connection: &Connection, player: &str) -> Option<String> {
    uncached(
        connection,
        player.to_owned(),
        PATH,
        "org.mpris.MediaPlayer2",
    )
    .await
    .ok()?
    .get_property::<String>("Identity")
    .await
    .ok()
}

/// The color of the art in `path`, worked out once for each picture.
fn tint(path: &Path) -> Option<u32> {
    type Seen = (PathBuf, Option<(SystemTime, u64)>);
    static KNOWN: Mutex<Option<HashMap<Seen, Option<u32>>>> = Mutex::new(None);
    let seen = (path.to_owned(), picture::stamp(path));
    if let Some(known) = lock(&KNOWN).get_or_insert_default().get(&seen) {
        return *known;
    }
    let tint = picture::decode(path).as_ref().and_then(picture::main_color);
    let mut known = lock(&KNOWN);
    let known = known.get_or_insert_default();
    if known.len() >= KEPT_ART {
        known.clear();
    }
    known.insert(seen, tint);
    tint
}

/// What the worker keeps between readings to choose the player island follows.
#[derive(Default)]
struct Following {
    /// The player followed last, followed again while none plays.
    preferred: Option<String>,
    /// Picked in the panel, and followed until another player starts playing.
    picked: Option<String>,
    /// Each player's last track, shown once it stops.
    last: HashMap<String, Track>,
    /// The players playing at the last reading.
    playing: HashSet<String>,
}

impl Following {
    fn choose(&mut self, all: &[Track]) -> Option<usize> {
        let started = all
            .iter()
            .find(|track| track.playing && !self.playing.contains(&track.player))
            .map(|track| track.player.clone());
        self.playing = all
            .iter()
            .filter(|track| track.playing)
            .map(|track| track.player.clone())
            .collect();
        if let Some(started) = started
            && self
                .picked
                .as_ref()
                .is_some_and(|picked| *picked != started)
        {
            self.picked = None;
        }
        let named = |name: &Option<String>| {
            all.iter()
                .position(|track| !track.stopped && Some(&track.player) == name.as_ref())
        };
        let followed = named(&self.picked)
            .or_else(|| named(&self.preferred).filter(|index| all[*index].playing))
            .or_else(|| all.iter().position(|track| !track.stopped && track.playing))
            .or_else(|| named(&self.preferred))
            .or_else(|| all.iter().position(|track| !track.stopped));
        if let Some(index) = followed {
            self.preferred = Some(all[index].player.clone());
        }
        followed
    }
}

fn players(connection: &Connection, following: &mut Following, changed: &Sender<Event>) -> Players {
    let names = block_on(async { DBusProxy::new(connection).await?.list_names().await })
        .unwrap_or_default();
    let buses: Vec<String> = names
        .iter()
        .map(|name| name.to_string())
        .filter(|name| name.starts_with(PREFIX))
        .collect();
    let read: Vec<Track> = block_on(join_all(buses.iter().map(|bus| read(connection, bus))))
        .into_iter()
        .flatten()
        .collect();
    let mut all = Vec::new();
    for mut track in read {
        if !track.stopped {
            track.art = track.art_url.as_deref().and_then(|url| art(url, changed));
            track.tint = track.art.as_deref().and_then(tint);
            following.last.insert(track.player.clone(), track.clone());
            all.push(track);
        } else if let Some(last) = following.last.get(&track.player) {
            all.push(Track {
                stopped: true,
                playing: false,
                shuffle: track.shuffle,
                repeat: track.repeat,
                read_at: track.read_at,
                ..last.clone()
            });
        }
    }
    following
        .last
        .retain(|player, _| all.iter().any(|track| track.player == *player));
    all.sort_by(|a, b| (&a.identity, &a.player).cmp(&(&b.identity, &b.player)));
    let followed = following.choose(&all);
    Players { all, followed }
}

fn proxy(connection: &Connection, player: &str) -> Option<zbus::Proxy<'static>> {
    block_on(uncached(connection, player.to_owned(), PATH, PLAYER)).ok()
}

fn control(connection: &Connection, track: &Track, control: &Control) {
    let Some(proxy) = proxy(connection, &track.player) else {
        return;
    };
    debug!(player = track.identity, ?control, "media control");
    let sent = match control {
        Control::PlayPause => block_on(proxy.call_method("PlayPause", &())).map(drop),
        Control::Next => block_on(proxy.call_method("Next", &())).map(drop),
        Control::Previous => block_on(proxy.call_method("Previous", &())).map(drop),
        Control::Seek(seconds) => {
            let Some(id) = track
                .track_id
                .as_deref()
                .and_then(|id| ObjectPath::try_from(id).ok())
            else {
                return;
            };
            block_on(proxy.call_method(
                "SetPosition",
                &(OwnedObjectPath::from(id), (seconds * 1e6) as i64),
            ))
            .map(drop)
        }
        Control::Shuffle(on) => {
            block_on(proxy.set_property("Shuffle", *on)).map_err(zbus::Error::from)
        }
        Control::Repeat(repeat) => {
            block_on(proxy.set_property("LoopStatus", repeat.word())).map_err(zbus::Error::from)
        }
        Control::Follow(_) | Control::Resume(_) => return,
    };
    if let Err(error) = sent {
        warn!(
            player = track.identity,
            ?control,
            "media control failed: {error}"
        );
    }
}

/// Carries out `command` on what `players` follows, or changes which one it follows.
fn obey(connection: &Connection, players: &Players, following: &mut Following, command: Control) {
    match command {
        Control::Follow(player) => following.picked = Some(player),
        Control::Resume(player) => {
            if let Some(proxy) = proxy(connection, &player)
                && let Err(error) = block_on(proxy.call_method("Play", &()))
            {
                warn!(player, "cannot play again: {error}");
            }
            following.picked = Some(player);
        }
        command => {
            if let Some(track) = players.current() {
                control(connection, track, &command);
            }
        }
    }
}

fn listen(connection: &Connection, events: Sender<Event>) {
    let rules = [
        MatchRule::builder()
            .msg_type(Type::Signal)
            .interface("org.freedesktop.DBus.Properties")
            .path(PATH)
            .build(),
        MatchRule::builder()
            .msg_type(Type::Signal)
            .interface(PLAYER)
            .member("Seeked")
            .path(PATH)
            .build(),
        MatchRule::builder()
            .msg_type(Type::Signal)
            .interface("org.freedesktop.DBus")
            .member("NameOwnerChanged")
            .arg0ns("org.mpris.MediaPlayer2")
            .build(),
    ];
    for rule in rules.into_iter().flatten() {
        let events = events.clone();
        let _ = follow("island-media-signals", connection, rule, move |_| {
            events.send(Event::Changed).is_ok()
        });
    }
}

fn worker(
    connection: &Connection,
    events: &Receiver<Event>,
    changed: &Sender<Event>,
    feed: &Feed<Players>,
) -> Ended {
    let mut following = Following::default();
    let mut last = players(connection, &mut following, changed);
    if !feed.publish(last.clone()) {
        return Ended::Unwanted;
    }
    let publish = |last: &mut Players, following: &mut Following| {
        let now = players(connection, following, changed);
        if now.same(last) {
            return true;
        }
        match (now.current(), last.current()) {
            (Some(new), old) if old.is_none_or(|old| old.player != new.player) => {
                info!(
                    player = new.identity,
                    bus = new.player,
                    "following a media player"
                );
            }
            (None, Some(old)) => info!(player = old.identity, "media player gone"),
            _ => {}
        }
        trace!(players = ?now, "players changed");
        *last = now.clone();
        feed.publish(now)
    };
    loop {
        match events.recv() {
            Ok(Event::Control(command)) => obey(connection, &last, &mut following, command),
            Ok(Event::Changed) => {
                let deadline = Instant::now() + MAX_BATCH;
                loop {
                    let left = deadline.saturating_duration_since(Instant::now());
                    if left.is_zero() {
                        break;
                    }
                    match events.recv_timeout(QUIET.min(left)) {
                        Ok(Event::Changed) => {}
                        Ok(Event::Control(command)) => {
                            obey(connection, &last, &mut following, command)
                        }
                        Err(_) => break,
                    }
                }
            }
            Err(_) => return Ended::Unwanted,
        }
        if !publish(&mut last, &mut following) {
            return Ended::Unwanted;
        }
    }
}

/// `None` without a session bus.
pub fn start(feed: Feed<Players>) -> Option<Player> {
    let connection = block_on(session_with_timeout()).ok()?;
    supervisor::spawn("island-media-art-prune", prune_art);
    let (events, receiver) = mpsc::channel();
    let (controls, control_receiver) = mpsc::channel::<Control>();
    listen(&connection, events.clone());
    supervisor::forward(
        "island-media-controls",
        control_receiver,
        events.clone(),
        Event::Control,
    );
    feed.supervise(move |feed| worker(&connection, &receiver, &events, feed));
    Some(Player { sender: controls })
}

#[cfg(test)]
#[path = "mpris_test.rs"]
mod tests;
