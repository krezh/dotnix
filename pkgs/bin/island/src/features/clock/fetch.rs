//! Fetching a feed: a `webcal://` link read as `https://`, and only what changed since it was last
//! fetched, as the server's `ETag` and `Last-Modified` allow.

use std::time::Duration;

use ureq::Agent;

const TIMEOUT: Duration = Duration::from_secs(30);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// Far more than any calendar.
const MOST_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The server could not be reached, such as while offline.
    Unreachable(String),
    /// It answered, but not with the feed, such as a link no longer shared.
    Refused(String),
}

impl Failure {
    pub fn words(&self) -> &str {
        match self {
            Failure::Unreachable(words) | Failure::Refused(words) => words,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fetched {
    /// `None` when unchanged since the last fetch.
    pub body: Option<String>,
    pub etag: Option<String>,
    pub modified: Option<String>,
}

pub fn agent() -> Agent {
    Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .timeout_connect(Some(CONNECT_TIMEOUT))
        .http_status_as_error(false)
        .build()
        .into()
}

/// The address to fetch, or why the link cannot be one.
pub fn address(link: &str) -> Result<String, String> {
    let link = link.trim();
    let (scheme, rest) = link
        .split_once("://")
        .ok_or_else(|| "it must start with https:// or webcal://, or be a path".to_owned())?;
    let scheme = match scheme.to_ascii_lowercase().as_str() {
        "https" | "webcal" | "webcals" => "https",
        _ => return Err("it must start with https:// or webcal://, or be a path".to_owned()),
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if host.is_empty() || host.contains(char::is_whitespace) || rest.contains(char::is_whitespace) {
        return Err("it is not a web address".to_owned());
    }
    Ok(format!("{scheme}://{rest}"))
}

/// The server's name, which is all of a link the panel shows.
pub fn host(link: &str) -> String {
    let rest = link.trim().split_once("://").map_or(link, |(_, rest)| rest);
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    host.rsplit_once('@')
        .map_or(host, |(_, host)| host)
        .to_ascii_lowercase()
}

/// `login` is the `Authorization` header its server wants, which is not passed on when it redirects.
pub fn fetch(
    agent: &Agent,
    link: &str,
    login: Option<&str>,
    etag: Option<&str>,
    modified: Option<&str>,
) -> Result<Fetched, Failure> {
    let address = address(link).map_err(Failure::Refused)?;
    let mut request = agent
        .get(&address)
        .header("Accept", "text/calendar, */*;q=0.5");
    if let Some(login) = login {
        request = request.header("Authorization", login);
    }
    if let Some(etag) = etag {
        request = request.header("If-None-Match", etag);
    }
    if let Some(modified) = modified {
        request = request.header("If-Modified-Since", modified);
    }
    let mut response = request
        .call()
        .map_err(|error| Failure::Unreachable(error.to_string()))?;
    let status = response.status();
    let header = |name: &str| {
        response
            .headers()
            .get(name)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned)
    };
    let etag = header("etag");
    let modified = header("last-modified");
    if status.as_u16() == 304 {
        return Ok(Fetched {
            body: None,
            etag,
            modified,
        });
    }
    if !status.is_success() {
        return Err(Failure::Refused(match status.canonical_reason() {
            Some(reason) => format!("{} {reason}", status.as_u16()),
            None => status.as_u16().to_string(),
        }));
    }
    let body = response
        .body_mut()
        .with_config()
        .limit(MOST_BYTES)
        .read_to_string()
        .map_err(|error| Failure::Unreachable(format!("cannot read the feed: {error}")))?;
    Ok(Fetched {
        body: Some(body),
        etag,
        modified,
    })
}

#[cfg(test)]
#[path = "fetch_test.rs"]
mod tests;
