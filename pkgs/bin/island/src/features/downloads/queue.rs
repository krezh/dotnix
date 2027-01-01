//! The downloads island knows, newest first, and what becomes of each as its engine speaks and
//! ends.

use std::path::{Path, PathBuf};

use super::{
    engine::{CANNOT_RESUME, News, Start},
    files::{self, Left},
    state::{Download, Stage, reason},
};

/// How many run at once; the rest wait for one to end.
pub const AT_ONCE: usize = 5;

#[derive(Clone, Debug)]
pub struct Entry {
    pub shown: Download,
    pub link: String,
    pub dir: PathBuf,
    /// Its file, once the engine named it.
    pub path: Option<PathBuf>,
    /// Which file that was, so one put in its place since is never taken for it.
    pub left: Option<Left>,
    /// The engine's code when it failed.
    pub code: i32,
    /// Paused by the user, rather than stopped along with island.
    pub paused: bool,
    complete: bool,
    said: String,
}

impl Entry {
    pub fn new(id: u64, link: String, dir: PathBuf) -> Self {
        Self {
            shown: Download {
                id,
                name: files::name_in(&link),
                stage: Stage::Waiting,
                total: 0,
                done: 0,
                rate: 0,
            },
            link,
            dir,
            path: None,
            left: None,
            code: 0,
            paused: false,
            complete: false,
            said: String::new(),
        }
    }

    /// The engine only ever writes right inside the folder it was given.
    fn locate(&mut self, path: PathBuf) -> bool {
        if path.parent() != Some(&self.dir) {
            return false;
        }
        let Some(name) = path.file_name() else {
            return false;
        };
        if self.path.as_ref() != Some(&path) || self.left.is_none() {
            self.shown.name = files::shown(&name.to_string_lossy());
            self.left = Left::at(&path);
            self.path = Some(path);
        }
        true
    }

    pub fn hear(&mut self, news: News) {
        match news {
            News::Progress { done, total, rate } => {
                // Before the server answers it knows less than what was known already.
                if total > 0 || self.shown.total == 0 {
                    self.shown.done = done;
                    self.shown.total = total;
                }
                if self.shown.stage == Stage::Active {
                    self.shown.rate = rate;
                }
            }
            News::File(path) => {
                self.locate(path);
            }
            News::Complete(path) => self.complete = self.locate(path),
            News::Failed(why) => self.said = why,
        }
    }

    pub fn started(&mut self) {
        self.shown.stage = Stage::Active;
        self.complete = false;
        self.code = 0;
        self.said.clear();
    }

    /// Its engine ended, `asked` to or by itself. Whether there is news of it.
    pub fn ended(&mut self, code: Option<i32>, asked: bool, now: i64) -> bool {
        self.shown.rate = 0;
        if self.left.is_none() {
            self.left = self.path.as_deref().and_then(Left::at);
        }
        match code {
            Some(0) if self.complete => {
                let size = self.path.as_deref().and_then(files::size);
                self.shown.total = size.unwrap_or(self.shown.total);
                self.shown.done = self.shown.total;
                self.shown.stage = Stage::Finished {
                    at: now,
                    gone: false,
                };
                true
            }
            _ if self.paused => {
                self.shown.stage = Stage::Paused;
                false
            }
            _ if asked => {
                self.shown.stage = Stage::Waiting;
                false
            }
            // Stopped from outside, as when the computer shuts down, so it goes on next time.
            Some(0) => {
                self.shown.stage = Stage::Paused;
                false
            }
            Some(code) => {
                self.code = code;
                self.shown.stage = Stage::Failed(reason(code, &self.said));
                true
            }
            None => {
                self.shown.stage = Stage::Failed("it stopped unexpectedly".to_owned());
                true
            }
        }
    }

    pub fn pause(&mut self) {
        if self.shown.is_running() {
            self.paused = true;
            self.shown.rate = 0;
            self.shown.stage = Stage::Paused;
        }
    }

    /// Lets a paused or failed one have another go, as soon as there is room.
    pub fn go_on(&mut self) {
        if matches!(self.shown.stage, Stage::Paused | Stage::Failed(_)) {
            self.paused = false;
            self.shown.stage = Stage::Waiting;
        }
    }

    /// Its unfinished file, unless something else was put in its place since.
    pub fn unfinished(&self) -> Option<&Path> {
        let path = self.path.as_deref()?;
        (self.left.is_some() && Left::at(path) == self.left).then_some(path)
    }

    /// How to start its engine: on with its unfinished file where that can be. Going on without
    /// the engine's record would take the holes in the file for done.
    pub fn start(&self, recorded: bool) -> Start {
        let name = self
            .unfinished()
            .and_then(|path| path.file_name()?.to_str())
            // It goes to the engine on a line of its own.
            .filter(|name| !name.contains(char::is_control));
        match name {
            None => Start::Fresh,
            Some(name) if recorded && self.code != CANNOT_RESUME => Start::Resume(name.to_owned()),
            Some(name) => Start::Over(name.to_owned()),
        }
    }
}

#[derive(Default)]
pub struct Queue {
    pub entries: Vec<Entry>,
}

impl Queue {
    /// One island never gave out before, so what is left of an older one is never taken for it.
    pub fn next_id(&self, now: i64) -> u64 {
        let last = self.entries.iter().map(|entry| entry.shown.id).max();
        u64::try_from(now)
            .unwrap_or(0)
            .max(last.map_or(1, |last| last + 1))
    }

    pub fn add(&mut self, entry: Entry) {
        self.entries.insert(0, entry);
    }

    /// Those remembered from before island started go beneath what came since.
    pub fn restore(&mut self, kept: Vec<Entry>) {
        for entry in kept {
            if self.find(entry.shown.id).is_none() {
                self.entries.push(entry);
            }
        }
    }

    pub fn find(&self, id: u64) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.shown.id == id)
    }

    pub fn find_mut(&mut self, id: u64) -> Option<&mut Entry> {
        self.entries.iter_mut().find(|entry| entry.shown.id == id)
    }

    pub fn remove(&mut self, id: u64) -> Option<Entry> {
        let at = self.entries.iter().position(|entry| entry.shown.id == id)?;
        Some(self.entries.remove(at))
    }

    pub fn downloads(&self) -> Vec<Download> {
        self.entries
            .iter()
            .map(|entry| entry.shown.clone())
            .collect()
    }

    /// The one waiting longest that `free` says can start.
    pub fn next(&self, free: impl Fn(u64) -> bool) -> Option<u64> {
        self.entries
            .iter()
            .rev()
            .filter(|entry| entry.shown.stage == Stage::Waiting)
            .map(|entry| entry.shown.id)
            .find(|id| free(*id))
    }

    /// Notes which finished files are no longer where they were put.
    pub fn look(&mut self) {
        for entry in &mut self.entries {
            if let Stage::Finished { gone, .. } = &mut entry.shown.stage {
                *gone = !entry.path.as_ref().is_some_and(|path| path.exists());
            }
        }
    }
}

#[cfg(test)]
#[path = "queue_test.rs"]
mod tests;
