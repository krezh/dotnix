//! Keeps a reviewed build from being collected for as long as its review may be open.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::Target;

pub struct GcRoot {
    pub path: PathBuf,
}

impl Drop for GcRoot {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_file(&self.path)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            eprintln!(
                "molt: failed to remove GC root {}: {error}",
                self.path.display()
            );
        }
    }
}

fn gc_root_directory() -> Option<PathBuf> {
    env::var_os("XDG_RUNTIME_DIR").map(|runtime| PathBuf::from(runtime).join("molt"))
}

fn gc_root_owner(name: &str) -> Option<u32> {
    let mut parts = name.strip_prefix("reviewed-")?.rsplitn(3, '-');
    parts.next()?.parse::<u64>().ok()?;
    let owner = parts.next()?.parse().ok()?;
    parts.next().map(|_| owner)
}

pub fn release_abandoned() {
    if let Some(directory) = gc_root_directory() {
        release_abandoned_in(&directory, |owner| {
            Path::new("/proc").join(owner.to_string()).exists()
        });
    }
}

fn release_abandoned_in(directory: &Path, running: impl Fn(u32) -> bool) {
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let abandoned = entry
            .file_name()
            .to_str()
            .and_then(gc_root_owner)
            .is_some_and(|owner| !running(owner));
        if abandoned && entry.file_type().is_ok_and(|kind| kind.is_symlink()) {
            drop(GcRoot { path: entry.path() });
        }
    }
}

pub(super) fn create_gc_root(target: Target, generation: u64) -> Result<Arc<GcRoot>, String> {
    let directory = gc_root_directory().ok_or(
        "XDG_RUNTIME_DIR is unset; cannot protect the reviewed build from garbage collection",
    )?;
    fs::create_dir_all(&directory)
        .map_err(|error| format!("failed to create {}: {error}", directory.display()))?;
    let target = target.slug();
    Ok(Arc::new(GcRoot {
        path: directory.join(format!(
            "reviewed-{target}-{}-{generation}",
            std::process::id()
        )),
    }))
}

#[cfg(test)]
#[path = "gc_root_test.rs"]
mod tests;
