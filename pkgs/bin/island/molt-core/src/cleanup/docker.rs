use std::env;
use std::fs;
use std::io::{ErrorKind, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Deserialize;
use serde::de::DeserializeOwned;

use super::model::{CleanupGroup, CleanupItem, CleanupKind};
use crate::units::duration_text;

const TIMEOUT: Duration = Duration::from_secs(30 * 60);
const SCAN_TIMEOUT: Duration = Duration::from_secs(60);
const POLL_INTERVAL: Duration = Duration::from_millis(250);
const OUTPUT_LIMIT: usize = 32 * 1024 * 1024;
const API_VERSION: &str = "v1.52";
const DEFAULT_SOCKET: &str = "/var/run/docker.sock";

/// What a named volume no container uses is listed as, so cleaning removes only those shown.
const UNUSED_VOLUME: &str = "Unused local volume";

/// Prune steps in the order the CLI's `system prune --all --volumes` runs them, plus build cache.
/// Volumes are pruned without `all`, so only anonymous ones go; named ones go one by one, and only
/// those the scan showed.
const PRUNE_STEPS: [(&str, &str); 5] = [
    ("containers/prune", "Docker container cleanup"),
    ("networks/prune", "Docker network cleanup"),
    ("volumes/prune", "Docker volume cleanup"),
    // filters={"dangling":["false"]}: remove every unused image, not only dangling ones.
    (
        "images/prune?filters=%7B%22dangling%22%3A%5B%22false%22%5D%7D",
        "Docker image cleanup",
    ),
    ("build/prune?all=true", "Docker builder cleanup"),
];

pub fn scan(cancellation: &AtomicBool) -> CleanupGroup {
    match endpoint() {
        Ok(socket) => scan_at(&socket, cancellation),
        Err(error) => CleanupGroup::unavailable(CleanupKind::Docker, error),
    }
}

pub fn clean(group: &CleanupGroup, cancellation: &AtomicBool) -> Result<u64, String> {
    let shown: Vec<&str> = group
        .items
        .iter()
        .filter(|item| item.detail == UNUSED_VOLUME)
        .map(|item| item.label.as_str())
        .collect();
    clean_at(&endpoint()?, &shown, cancellation)
}

fn scan_at(socket: &Path, cancellation: &AtomicBool) -> CleanupGroup {
    let usage: DiskUsage = match request(
        socket,
        "GET",
        "system/df?verbose=1",
        cancellation,
        SCAN_TIMEOUT,
    )
    .and_then(|body| decode(&body, "Docker storage scan"))
    {
        Ok(usage) => usage,
        Err(error) => return CleanupGroup::unavailable(CleanupKind::Docker, error),
    };

    CleanupGroup {
        kind: CleanupKind::Docker,
        available: true,
        reclaimable: usage.reclaimable(),
        items: usage.items(now_secs()),
        note: Some(
            "Removes unused images, stopped containers with their unnamed volumes, build cache and the volumes listed here. A named volume any container uses, running or stopped, is kept."
                .to_owned(),
        ),
        volumes: Vec::new(),
    }
}

/// The named volumes of `shown` that no container uses now, with their sizes, read before
/// anything is removed: a stopped container's volume is in use until that container goes.
fn still_unused(
    socket: &Path,
    shown: &[&str],
    cancellation: &AtomicBool,
) -> Result<Vec<(String, u64)>, String> {
    if shown.is_empty() {
        return Ok(Vec::new());
    }
    let usage: DiskUsage = request(
        socket,
        "GET",
        "system/df?verbose=1",
        cancellation,
        SCAN_TIMEOUT,
    )
    .and_then(|body| decode(&body, "Docker storage scan"))?;
    Ok(usage
        .volume_usage
        .items
        .into_iter()
        .filter(|volume| volume.usage_data.ref_count == 0 && shown.contains(&volume.name.as_str()))
        .map(|volume| {
            let size = u64::try_from(volume.usage_data.size).unwrap_or(0);
            (volume.name, size)
        })
        .collect())
}

/// `name` as one segment of a request path.
fn path_segment(name: &str) -> String {
    name.bytes()
        .map(|byte| match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' => {
                char::from(byte).to_string()
            }
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

fn clean_at(socket: &Path, shown: &[&str], cancellation: &AtomicBool) -> Result<u64, String> {
    let mut reclaimed = 0_u64;
    let mut errors = Vec::new();

    for (volume, size) in still_unused(socket, shown, cancellation)? {
        let path = format!("volumes/{}", path_segment(&volume));
        match request(socket, "DELETE", &path, cancellation, TIMEOUT) {
            Ok(_) => reclaimed = reclaimed.saturating_add(size),
            Err(error) if error == crate::command::CANCELLED => return Err(error),
            Err(error) => errors.push(format!("Docker volume {volume} cleanup failed: {error}")),
        }
    }

    for (path, name) in PRUNE_STEPS {
        match request(socket, "POST", path, cancellation, TIMEOUT)
            .and_then(|body| decode::<Pruned>(&body, name))
        {
            Ok(pruned) => reclaimed = reclaimed.saturating_add(pruned.space_reclaimed),
            Err(error) if error == crate::command::CANCELLED => return Err(error),
            Err(error) => errors.push(format!("{name} failed: {error}")),
        }
    }

    if errors.is_empty() {
        Ok(reclaimed)
    } else {
        Err(errors.join("; "))
    }
}

fn endpoint() -> Result<PathBuf, String> {
    let var = |name: &str| env::var(name).ok().filter(|value| !value.is_empty());
    let config_dir = var("DOCKER_CONFIG")
        .map(PathBuf::from)
        .or_else(|| var("HOME").map(|home| Path::new(&home).join(".docker")));
    resolve_socket(
        var("DOCKER_HOST").as_deref(),
        var("DOCKER_CONTEXT").as_deref(),
        config_dir.as_deref(),
    )
}

/// Mirrors the docker CLI: `DOCKER_HOST`, then `DOCKER_CONTEXT`, then the config's
/// `currentContext`, then the default socket.
fn resolve_socket(
    docker_host: Option<&str>,
    docker_context: Option<&str>,
    config_dir: Option<&Path>,
) -> Result<PathBuf, String> {
    if let Some(host) = docker_host {
        return unix_socket(host, "DOCKER_HOST");
    }
    let context = match docker_context {
        Some(context) => Some(context.to_owned()),
        None => config_dir.and_then(current_context),
    };
    match (context, config_dir) {
        (Some(context), Some(config_dir)) if context != "default" => {
            context_host(config_dir, &context)
                .and_then(|host| unix_socket(&host, &format!("Docker context {context}")))
        }
        (Some(context), None) if context != "default" => Err(format!(
            "Docker context {context} cannot be resolved without a Docker config directory"
        )),
        _ => Ok(PathBuf::from(DEFAULT_SOCKET)),
    }
}

fn unix_socket(host: &str, source: &str) -> Result<PathBuf, String> {
    host.strip_prefix("unix://")
        .map(PathBuf::from)
        .ok_or_else(|| {
            format!("{source} points to {host}; only unix:// Docker sockets are supported")
        })
}

fn current_context(config_dir: &Path) -> Option<String> {
    #[derive(Deserialize, Default)]
    #[serde(default, rename_all = "camelCase")]
    struct Config {
        current_context: Option<String>,
    }
    let bytes = fs::read(config_dir.join("config.json")).ok()?;
    serde_json::from_slice::<Config>(&bytes)
        .ok()?
        .current_context
        .filter(|context| !context.is_empty())
}

fn context_host(config_dir: &Path, context: &str) -> Result<String, String> {
    #[derive(Deserialize, Default)]
    #[serde(default, rename_all = "PascalCase")]
    struct Meta {
        name: String,
        endpoints: Endpoints,
    }
    #[derive(Deserialize, Default)]
    #[serde(default)]
    struct Endpoints {
        docker: Endpoint,
    }
    #[derive(Deserialize, Default)]
    #[serde(default, rename_all = "PascalCase")]
    struct Endpoint {
        host: String,
    }

    let not_found = || format!("Docker context {context} was not found");
    let entries = fs::read_dir(config_dir.join("contexts/meta")).map_err(|_| not_found())?;
    entries
        .flatten()
        .filter_map(|entry| fs::read(entry.path().join("meta.json")).ok())
        .filter_map(|bytes| serde_json::from_slice::<Meta>(&bytes).ok())
        .find(|meta| meta.name == context)
        .map(|meta| meta.endpoints.docker.host)
        .ok_or_else(not_found)
}

fn request(
    socket: &Path,
    method: &str,
    path: &str,
    cancellation: &AtomicBool,
    timeout: Duration,
) -> Result<Vec<u8>, String> {
    let deadline = Instant::now() + timeout;
    let mut stream = UnixStream::connect(socket)
        .map_err(|error| format!("Docker is not reachable at {}: {error}", socket.display()))?;
    let io_error = |error: std::io::Error| format!("Docker request failed: {error}");
    stream
        .set_read_timeout(Some(POLL_INTERVAL))
        .map_err(io_error)?;
    stream
        .set_write_timeout(Some(SCAN_TIMEOUT))
        .map_err(io_error)?;
    write!(
        stream,
        "{method} /{API_VERSION}/{path} HTTP/1.1\r\nHost: docker\r\nConnection: close\r\nContent-Length: 0\r\n\r\n"
    )
    .map_err(io_error)?;

    let mut response = Vec::new();
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        if cancellation.load(Ordering::Relaxed) {
            return Err(crate::command::CANCELLED.to_owned());
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "Docker did not respond within {} seconds",
                timeout.as_secs()
            ));
        }
        match stream.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => {
                response.extend_from_slice(&buffer[..read]);
                if response.len() > OUTPUT_LIMIT {
                    return Err("Docker response exceeded the size limit".to_owned());
                }
            }
            Err(error)
                if matches!(
                    error.kind(),
                    ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted
                ) => {}
            Err(error) => return Err(io_error(error)),
        }
    }
    parse_response(&response)
}

fn parse_response(response: &[u8]) -> Result<Vec<u8>, String> {
    let malformed = || "Docker returned a malformed HTTP response".to_owned();
    let split = response
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .ok_or_else(malformed)?;
    let head = std::str::from_utf8(&response[..split]).map_err(|_| malformed())?;
    let raw_body = &response[split + 4..];
    let mut lines = head.split("\r\n");
    let status_line = lines.next().ok_or_else(malformed)?;
    let status: u16 = status_line
        .split(' ')
        .nth(1)
        .and_then(|code| code.parse().ok())
        .ok_or_else(malformed)?;
    let chunked = lines.any(|line| {
        line.split_once(':').is_some_and(|(name, value)| {
            name.trim().eq_ignore_ascii_case("transfer-encoding")
                && value.to_ascii_lowercase().contains("chunked")
        })
    });
    let body = if chunked {
        decode_chunked(raw_body).ok_or_else(malformed)?
    } else {
        raw_body.to_vec()
    };

    if (200..300).contains(&status) {
        return Ok(body);
    }
    #[derive(Deserialize)]
    struct ErrorBody {
        message: String,
    }
    Err(serde_json::from_slice::<ErrorBody>(&body)
        .map(|error| error.message)
        .unwrap_or_else(|_| status_line.to_owned()))
}

fn decode_chunked(mut input: &[u8]) -> Option<Vec<u8>> {
    let mut body = Vec::new();
    loop {
        let line_end = input.windows(2).position(|window| window == b"\r\n")?;
        let size_line = std::str::from_utf8(&input[..line_end]).ok()?;
        let size_text = size_line.split(';').next()?.trim();
        let size = usize::from_str_radix(size_text, 16).ok()?;
        input = &input[line_end + 2..];
        if size == 0 {
            return Some(body);
        }
        body.extend_from_slice(input.get(..size)?);
        input = input.get(size..)?.strip_prefix(b"\r\n")?;
    }
}

fn decode<T: DeserializeOwned>(body: &[u8], name: &str) -> Result<T, String> {
    serde_json::from_slice(body).map_err(|error| format!("{name} returned invalid JSON: {error}"))
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "PascalCase")]
struct Pruned {
    space_reclaimed: u64,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "PascalCase")]
struct DiskUsage {
    image_usage: Usage<Image>,
    container_usage: Usage<Container>,
    volume_usage: Usage<Volume>,
    build_cache_usage: Usage<BuildCache>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "PascalCase")]
struct Usage<T> {
    reclaimable: u64,
    items: Vec<T>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "PascalCase")]
struct Image {
    id: String,
    repo_tags: Vec<String>,
    created: i64,
    size: i64,
    containers: i64,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "PascalCase")]
struct Container {
    id: String,
    names: Vec<String>,
    size_rw: i64,
    state: String,
    status: String,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "PascalCase")]
struct Volume {
    name: String,
    usage_data: VolumeUsageData,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "PascalCase")]
struct VolumeUsageData {
    size: i64,
    ref_count: i64,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "PascalCase")]
struct BuildCache {
    #[serde(rename = "ID")]
    id: String,
    description: String,
    in_use: bool,
    size: i64,
}

impl DiskUsage {
    fn reclaimable(&self) -> u64 {
        [
            self.image_usage.reclaimable,
            self.container_usage.reclaimable,
            self.volume_usage.reclaimable,
            self.build_cache_usage.reclaimable,
        ]
        .into_iter()
        .fold(0, u64::saturating_add)
    }

    fn items(self, now: i64) -> Vec<CleanupItem> {
        let images = self
            .image_usage
            .items
            .into_iter()
            .filter(|image| image.containers == 0)
            .map(|image| {
                let id = short_id(&image.id);
                let label = image
                    .repo_tags
                    .iter()
                    .find(|tag| *tag != "<none>:<none>")
                    .map_or_else(|| id.to_owned(), Clone::clone);
                let age = u64::try_from(now.saturating_sub(image.created)).unwrap_or(0);
                item(
                    label,
                    format!("Unused image · {} old · {id}", duration_text(age)),
                    image.size,
                )
            });
        let containers = self
            .container_usage
            .items
            .into_iter()
            .filter(|container| container.state != "running")
            .map(|container| {
                let label = container
                    .names
                    .first()
                    .map(|name| name.trim_start_matches('/').to_owned())
                    .unwrap_or_else(|| short_id(&container.id).to_owned());
                item(
                    label,
                    format!("Stopped container · {}", container.status),
                    container.size_rw,
                )
            });
        let volumes = self
            .volume_usage
            .items
            .into_iter()
            .filter(|volume| volume.usage_data.ref_count == 0)
            .map(|volume| {
                item(
                    volume.name,
                    UNUSED_VOLUME.to_owned(),
                    volume.usage_data.size,
                )
            });
        let caches = self
            .build_cache_usage
            .items
            .into_iter()
            .filter(|cache| !cache.in_use)
            .map(|cache| {
                item(
                    short_id(&cache.id).to_owned(),
                    format!("Build cache · {}", cache.description),
                    cache.size,
                )
            });

        let mut items: Vec<CleanupItem> = images
            .chain(containers)
            .chain(volumes)
            .chain(caches)
            .collect();
        items.sort_by(|left, right| {
            right
                .bytes
                .cmp(&left.bytes)
                .then_with(|| left.label.cmp(&right.label))
        });
        items
    }
}

fn item(label: String, detail: String, size: i64) -> CleanupItem {
    CleanupItem {
        label,
        detail,
        bytes: u64::try_from(size).ok(),
        path: None,
    }
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX)
        })
}

fn short_id(id: &str) -> &str {
    let id = id.strip_prefix("sha256:").unwrap_or(id);
    id.get(..12).unwrap_or(id)
}

#[cfg(test)]
#[path = "docker_test.rs"]
mod tests;
