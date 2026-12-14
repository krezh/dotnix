//! Keeps a copy of the wallpapers awww shows and of `~/.face` where the login screen can read them,
//! as it runs as a user of its own that cannot look into anyone's home. Only where that folder has
//! been made for this user, so a machine without the login screen is left alone.

use std::{
    ffi::CStr,
    fs, io,
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
    sync::mpsc,
    time::Duration,
};

use notify::{RecursiveMode, Watcher};
use tracing::{debug, warn};

use crate::{lock::wallpaper, paths, supervisor};

/// What the login screen keeps, each user's in a folder of their own, unless
/// `ISLAND_GREET_STATE` says elsewhere, as for trying it out.
const STATE: &str = "/var/cache/island-greet";
/// awww writes a note at a time; they are copied once it has done.
const SETTLES: Duration = Duration::from_millis(300);

pub fn state() -> PathBuf {
    std::env::var_os("ISLAND_GREET_STATE").map_or_else(|| PathBuf::from(STATE), PathBuf::from)
}

/// Where `user`'s copies are kept.
pub fn kept(user: &str) -> PathBuf {
    state().join(user)
}

/// awww's notes as the login screen reads them, in `kept`.
pub fn notes(kept: &Path) -> PathBuf {
    kept.join("awww")
}

pub fn face(kept: &Path) -> PathBuf {
    kept.join("face")
}

/// Who runs this.
fn user() -> Option<String> {
    // Points into libc's own memory, copied before anything else asks.
    unsafe {
        let entry = libc::getpwuid(libc::getuid());
        if entry.is_null() {
            return None;
        }
        Some(
            CStr::from_ptr((*entry).pw_name)
                .to_string_lossy()
                .into_owned(),
        )
    }
}

/// Starts keeping the copies up to date, where there is a folder for them.
pub fn keep() {
    let Some(kept) = user().map(|user| kept(&user)) else {
        return;
    };
    // Its own uid, which it always has.
    let me = unsafe { libc::getuid() };
    let ours = fs::metadata(&kept).is_ok_and(|meta| meta.is_dir() && meta.uid() == me);
    if !ours {
        return;
    }
    supervisor::spawn("island-greet-keep", move || run(&kept));
}

/// What changed, as far as the copies go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Changed {
    Papers,
    Face,
}

/// What `event` changed, with awww's cache in `cache` and the user's picture at `home_face`.
fn changed(
    event: &notify::Event,
    cache: Option<&Path>,
    home_face: Option<&Path>,
) -> Option<Changed> {
    if !event.kind.is_access()
        && home_face.is_some_and(|home_face| event.paths.iter().any(|path| path == home_face))
    {
        return Some(Changed::Face);
    }
    let papers = cache.is_some_and(|cache| {
        event.paths.iter().any(|path| {
            let within =
                (event.kind.is_create() || event.kind.is_modify()) && path.starts_with(cache);
            let on_the_way = event.kind.is_create() && cache.starts_with(path);
            within || on_the_way
        })
    });
    papers.then_some(Changed::Papers)
}

/// Keeps the copies in `kept` up to date with awww's cache and the user's picture, and what it
/// listens to them with.
struct Keeper {
    kept: PathBuf,
    cache: Option<PathBuf>,
    home_face: Option<PathBuf>,
    watcher: notify::RecommendedWatcher,
    /// Whether awww's cache itself is heard, not only the nearest folder above it.
    cache_heard: bool,
    /// Whether anything is heard at all.
    hearing: bool,
}

impl Keeper {
    /// Tells `sender` what changes. It hears awww's cache from the first `heard`, which brings the
    /// copies up to date once it listens.
    fn new(
        kept: PathBuf,
        cache: Option<PathBuf>,
        home_face: Option<PathBuf>,
        sender: mpsc::Sender<Changed>,
    ) -> notify::Result<Self> {
        let (watched_cache, watched_face) = (cache.clone(), home_face.clone());
        let watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
            if let Ok(event) = event
                && let Some(what) =
                    changed(&event, watched_cache.as_deref(), watched_face.as_deref())
            {
                let _ = sender.send(what);
            }
        })?;
        let mut keeper = Self {
            kept,
            cache,
            home_face,
            watcher,
            cache_heard: false,
            hearing: false,
        };
        if let Some(home) = keeper.home_face.clone().as_deref().and_then(Path::parent) {
            match keeper.watcher.watch(home, RecursiveMode::NonRecursive) {
                Ok(()) => keeper.hearing = true,
                Err(error) => warn!("cannot hear ~/.face change: {error}"),
            }
        }
        Ok(keeper)
    }

    /// Listens to the nearest folder there is above awww's cache, to hear the cache made or made
    /// again, then to the cache itself where there is one.
    fn hear_cache(&mut self) {
        let Some(cache) = self.cache.clone() else {
            return;
        };
        if let Some(above) = cache.ancestors().skip(1).find(|folder| folder.is_dir()) {
            match self.watcher.watch(above, RecursiveMode::NonRecursive) {
                Ok(()) => self.hearing = true,
                Err(error) => warn!("cannot hear awww make its cache: {error}"),
            }
        }
        self.cache_heard = self.watcher.watch(&cache, RecursiveMode::Recursive).is_ok();
        self.hearing |= self.cache_heard;
    }

    /// Brings the copies up to date with `what` changed, listening before it looks.
    fn heard(&mut self, what: &[Changed]) {
        if what.contains(&Changed::Papers)
            && let Some(cache) = self.cache.clone()
        {
            self.hear_cache();
            copy_papers(&cache, &self.kept);
        }
        if let Some(home_face) = &self.home_face
            && what.contains(&Changed::Face)
        {
            keep_face(home_face, &face(&self.kept));
        }
    }
}

fn run(kept: &Path) {
    let cache = wallpaper::cache();
    let home_face = paths::home().map(|home| home.join(".face"));
    let (sender, heard) = mpsc::channel();
    let mut keeper = match Keeper::new(kept.to_owned(), cache.clone(), home_face.clone(), sender) {
        Ok(keeper) => keeper,
        Err(error) => {
            warn!("cannot watch awww's cache or ~/.face: {error}");
            if let Some(cache) = &cache {
                copy_papers(cache, kept);
            }
            if let Some(home_face) = &home_face {
                keep_face(home_face, &face(kept));
            }
            return;
        }
    };
    keeper.heard(&[Changed::Papers, Changed::Face]);
    if !keeper.hearing {
        return;
    }
    while let Ok(first) = heard.recv() {
        let mut what = vec![first];
        while let Ok(more) = heard.recv_timeout(SETTLES) {
            what.push(more);
        }
        keeper.heard(&what);
    }
}

/// Copies the user's picture where it changed, and drops the copy once it is gone.
fn keep_face(home_face: &Path, kept_face: &Path) {
    let kept = if home_face.exists() {
        copy_changed(home_face, kept_face)
    } else {
        match fs::remove_file(kept_face) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            done => done,
        }
    };
    if let Err(error) = kept {
        warn!("cannot keep ~/.face for the login screen: {error}");
    }
}

/// Copies the pictures awww shows and its notes of them, naming the copies.
fn copy_papers(cache: &Path, kept: &Path) {
    let papers = kept.join("papers");
    let notes_of = notes(kept);
    let notes = notes_of.join("island");
    for folder in [&papers, &notes_of, &notes] {
        let made = fs::create_dir_all(folder)
            .and_then(|()| fs::set_permissions(folder, fs::Permissions::from_mode(0o755)));
        if let Err(error) = made {
            return warn!("cannot keep the wallpapers for the login screen: {error}");
        }
    }
    for (output, note, picture) in wallpaper::notes(cache) {
        let kind = picture
            .extension()
            .map(|kind| kind.to_string_lossy().into_owned());
        let copy = papers.join(match kind {
            Some(kind) => format!("{output}.{kind}"),
            None => output.clone(),
        });
        let done = copy_changed(&picture, &copy)
            .and_then(|()| write(&notes.join(&output), &wallpaper::relocated(&note, &copy)));
        match done {
            Ok(()) => debug!(output, "wallpaper kept for the login screen"),
            Err(error) => warn!(
                output,
                "cannot keep the wallpaper for the login screen: {error}"
            ),
        }
    }
}

/// Copies `from` to `to` unless it is there as it is.
fn copy_changed(from: &Path, to: &Path) -> io::Result<()> {
    write(to, &fs::read(from)?)
}

/// Writes `bytes` to `path` whole, readable by anyone, so the login screen never reads half of it.
fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if fs::read(path).is_ok_and(|was| was == bytes) {
        return Ok(());
    }
    let fresh = path.with_extension("new");
    fs::write(&fresh, bytes)?;
    fs::set_permissions(&fresh, fs::Permissions::from_mode(0o644))?;
    fs::rename(fresh, path)
}

#[cfg(test)]
#[path = "keep_test.rs"]
mod tests;
