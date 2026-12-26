use super::worker::Event;
use crate::sync::lock;
use crate::{paths, supervisor, uri};
use std::cmp::Reverse;
use std::collections::HashSet;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, SystemTime};
use std::{fs, thread};
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    net::ToSocketAddrs,
    os::unix::fs::PermissionsExt,
};
use tracing::debug;

const KEPT_ART: usize = 200;

fn art_dir() -> Option<PathBuf> {
    paths::cache().map(|cache| cache.join("art"))
}

/// All but the newest `kept`.
fn oldest(mut files: Vec<(SystemTime, PathBuf)>, kept: usize) -> Vec<PathBuf> {
    files.sort_by_key(|(at, _)| Reverse(*at));
    files.into_iter().skip(kept).map(|(_, path)| path).collect()
}

pub(super) fn prune_art() {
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
pub(super) fn art(url: &str, changed: &Sender<Event>) -> Option<PathBuf> {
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

#[cfg(test)]
#[path = "artwork_test.rs"]
mod tests;
