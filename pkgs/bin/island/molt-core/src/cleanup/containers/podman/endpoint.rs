//! Rootless Podman uses the current user's runtime and data directories.
use std::env;
use std::path::PathBuf;

use super::super::api::Engine;
use crate::cleanup::CleanupKind;
use crate::cleanup::filesystem::home;

pub(super) const PODMAN: Engine = Engine {
    kind: CleanupKind::Podman,
    prefix: "v6.2.1/libpod",
    usage_path: "system/df",
};

pub(super) fn endpoint() -> Result<PathBuf, String> {
    env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|root| root.is_absolute())
        .map(|root| root.join("podman/podman.sock"))
        .ok_or_else(|| "Cannot locate the Podman socket without XDG_RUNTIME_DIR".to_owned())
}

pub fn storage() -> Option<PathBuf> {
    env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|root| root.is_absolute())
        .or_else(|| home().map(|home| home.join(".local/share")))
        .map(|root| root.join("containers/storage"))
}
