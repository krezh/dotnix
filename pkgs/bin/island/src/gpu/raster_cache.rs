//! Pictures as the atlas takes them, kept on disk so they are made only once.

use std::{
    fs::{self, File},
    hash::{DefaultHasher, Hash, Hasher},
    io,
    path::{Path, PathBuf},
    process,
    time::{Duration, SystemTime},
};

use super::decode::Key;

/// Raised whenever pictures come out different from the same file, so those kept are made again.
const FORMAT: u32 = 1;
const UNUSED_FOR: Duration = Duration::from_secs(30 * 24 * 60 * 60);

#[derive(Clone)]
pub struct RasterCache {
    dir: Option<PathBuf>,
}

fn header((name, width, height): &Key) -> Vec<u8> {
    format!("{FORMAT} {width} {height} {name}\0").into_bytes()
}

impl RasterCache {
    pub fn new(dir: Option<PathBuf>) -> Self {
        Self { dir }
    }

    fn file(&self, key: &Key) -> Option<PathBuf> {
        let mut hasher = DefaultHasher::new();
        (FORMAT, key).hash(&mut hasher);
        let name = format!("{:016x}", hasher.finish());
        self.dir.as_ref().map(|dir| dir.join(name))
    }

    pub fn load(&self, key: &Key) -> Option<Vec<u8>> {
        let mut bytes = fs::read(self.file(key)?).ok()?;
        let header = header(key);
        let whole = header.len() + key.1 as usize * key.2 as usize * 4;
        if bytes.len() != whole || !bytes.starts_with(&header) {
            return None;
        }
        Some(bytes.split_off(header.len()))
    }

    /// Whether it is there, marking it as used if so.
    pub fn renew(&self, key: &Key) -> bool {
        if self.load(key).is_none() {
            return false;
        }
        if let Some(file) = self.file(key).and_then(|path| File::open(path).ok()) {
            let _ = file.set_modified(SystemTime::now());
        }
        true
    }

    pub fn store(&self, key: &Key, rgba: &[u8]) -> io::Result<()> {
        let path = self.file(key).ok_or(io::ErrorKind::NotFound)?;
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let partial = path.with_extension(process::id().to_string());
        let written = fs::write(&partial, [&header(key), rgba].concat())
            .and_then(|()| fs::rename(&partial, &path));
        if written.is_err() {
            let _ = fs::remove_file(&partial);
        }
        written
    }

    /// Deletes what has not been used for a while, such as icons of apps since removed.
    pub fn prune(&self) {
        if let Some(dir) = &self.dir {
            prune(dir, SystemTime::now() - UNUSED_FOR);
        }
    }
}

fn prune(dir: &Path, before: SystemTime) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let used = entry.metadata().and_then(|metadata| metadata.modified());
        if used.is_ok_and(|used| used < before) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

#[cfg(test)]
#[path = "raster_cache_test.rs"]
mod tests;
