use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::super::api::Engine;
use crate::cleanup::CleanupKind;

pub(super) const DOCKER: Engine = Engine {
    kind: CleanupKind::Docker,
    prefix: "v1.52",
    usage_path: "system/df?verbose=1",
};
const DEFAULT_SOCKET: &str = "/var/run/docker.sock";

pub(super) fn endpoint() -> Result<PathBuf, String> {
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
#[cfg(test)]
#[path = "endpoint_test.rs"]
mod tests;
