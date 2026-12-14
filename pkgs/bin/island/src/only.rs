//! What there may be only one of on each display, kept by a lock on a file that lasts for as long as
//! the file is held, however its holder ends.

use std::{
    env,
    fs::{File, OpenOptions},
    os::fd::AsRawFd,
    path::PathBuf,
};

use crate::{paths, profile};

fn path(what: &str) -> Option<PathBuf> {
    let display = env::var("WAYLAND_DISPLAY").unwrap_or_else(|_| "wayland-0".to_owned());
    let name = display.replace('/', "-");
    Some(paths::runtime_root()?.join(format!("{}-{what}-{name}", profile::folder())))
}

fn take(file: &File, how: i32) -> bool {
    // The file outlives the call.
    unsafe { libc::flock(file.as_raw_fd(), how | libc::LOCK_NB) == 0 }
}

/// Makes this the only `what` for as long as the file is kept; `None` if there already is one.
pub fn hold(what: &str) -> Result<Option<File>, String> {
    let path = path(what).ok_or("XDG_RUNTIME_DIR is not set")?;
    let file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(&path)
        .map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(take(&file, libc::LOCK_EX).then_some(file))
}

/// The file of the `what` there is now, if there is one.
pub fn held(what: &str) -> Option<File> {
    let file = File::open(path(what)?).ok()?;
    (!take(&file, libc::LOCK_SH)).then_some(file)
}
