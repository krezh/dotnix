//! Reads and frames pictures on a thread of its own, so the frame that first shows one, often the
//! first of a panel opening, is not held up by it.

use std::{
    collections::HashSet,
    panic::{self, AssertUnwindSafe},
    path::PathBuf,
    sync::{Arc, mpsc},
    task::{Context, Poll},
};

use futures::{
    Stream,
    channel::mpsc::{UnboundedReceiver, unbounded},
};
use image::RgbaImage;

use super::{
    paint::{Framing, framed_picture},
    raster_cache::RasterCache,
};
use crate::supervisor;

/// A picture at a size, in a framing, as the painter keeps it.
pub type Key = (String, u32, u32);

pub enum Source {
    File(PathBuf),
    /// Blue first.
    Pixels(Arc<RgbaImage>),
}

struct Job {
    key: Key,
    source: Source,
    framing: Framing,
    /// Goes to the disk cache rather than back.
    keep: bool,
}

pub enum Made {
    /// In the disk cache.
    Kept,
    /// Red first and premultiplied, its key's size; `None` if it could not be read.
    Pixels(Option<Vec<u8>>),
}

impl Job {
    fn make(&self, cache: &RasterCache) -> Made {
        if self.keep && cache.renew(&self.key) {
            return Made::Kept;
        }
        let size = (self.key.1, self.key.2);
        let rgba = framed_picture(&self.source, size, self.framing);
        match &rgba {
            Some(pixels) if self.keep && cache.store(&self.key, pixels).is_ok() => Made::Kept,
            _ => Made::Pixels(rgba),
        }
    }
}

pub struct Done {
    pub key: Key,
    pub made: Made,
    /// Held until taken in, so a pixel picture's place is not reused before then.
    _source: Source,
}

pub struct Decoder {
    jobs: Option<mpsc::Sender<Job>>,
    done: UnboundedReceiver<Done>,
    pending: HashSet<Key>,
}

impl Decoder {
    pub fn new(cache: RasterCache) -> Self {
        let (jobs, asked) = mpsc::channel::<Job>();
        let (finished, done) = unbounded();
        supervisor::spawn("island-pictures", move || {
            let mut pruned = false;
            for job in asked {
                if job.keep && !pruned {
                    pruned = true;
                    cache.prune();
                }
                let made = panic::catch_unwind(AssertUnwindSafe(|| job.make(&cache)))
                    .unwrap_or(Made::Pixels(None));
                let done = Done {
                    key: job.key,
                    made,
                    _source: job.source,
                };
                if finished.unbounded_send(done).is_err() {
                    return;
                }
            }
        });
        Self {
            jobs: Some(jobs),
            done,
            pending: HashSet::new(),
        }
    }

    pub fn is_pending(&self, key: &Key) -> bool {
        self.pending.contains(key)
    }

    pub fn is_idle(&self) -> bool {
        self.pending.is_empty()
    }

    /// Sends it to be made, or gives it back to be made where it is wanted.
    pub fn ask(&mut self, key: &Key, source: Source, framing: Framing) -> Result<(), Source> {
        self.send(key, source, framing, false)
    }

    /// Has the file at `path` made into the disk cache, unless it is there. Whether it was sent.
    pub fn keep(&mut self, key: &Key, path: PathBuf, framing: Framing) -> bool {
        self.send(key, Source::File(path), framing, true).is_ok()
    }

    fn send(
        &mut self,
        key: &Key,
        source: Source,
        framing: Framing,
        keep: bool,
    ) -> Result<(), Source> {
        if self.pending.contains(key) {
            return Ok(());
        }
        let Some(jobs) = &self.jobs else {
            return Err(source);
        };
        let job = Job {
            key: key.clone(),
            source,
            framing,
            keep,
        };
        if let Err(mpsc::SendError(job)) = jobs.send(job) {
            self.jobs = None;
            return Err(job.source);
        }
        self.pending.insert(key.clone());
        Ok(())
    }

    /// What has been made since last asked.
    pub fn finished(&mut self, cx: &mut Context<'_>) -> Vec<Done> {
        let mut done = Vec::new();
        while let Poll::Ready(Some(item)) = std::pin::Pin::new(&mut self.done).poll_next(cx) {
            self.pending.remove(&item.key);
            done.push(item);
        }
        done
    }
}
