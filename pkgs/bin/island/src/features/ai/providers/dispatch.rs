use std::time::Duration;

use serde_json::Value;

use super::{agy, claude, omp};
use crate::features::ai::state::{Credits, Provider, Severity, Source, SourceReport};

pub(in crate::features::ai) const TIMEOUT: Duration = Duration::from_secs(20);

/// Why a source could not be read; `wait` when it asked to be left alone, for as long as it said.
#[derive(Debug)]
pub(in crate::features::ai) struct Failure {
    pub(in crate::features::ai) message: String,
    pub(in crate::features::ai) wait: Option<Option<Duration>>,
}

impl From<String> for Failure {
    fn from(message: String) -> Self {
        Self {
            message,
            wait: None,
        }
    }
}

pub(in crate::features::ai) use claude::usage::redeem;

pub(in crate::features::ai) fn fetch(
    source: Source,
    program: &str,
    publish_cached: impl FnOnce(Option<String>, Option<Provider>),
) -> Result<SourceReport, Failure> {
    match source {
        Source::Omp => omp::usage::fetch(program).map_err(Failure::from),
        Source::Claude => claude::usage::fetch(publish_cached),
        Source::Agy => agy::usage::fetch(program).map_err(Failure::from),
    }
}

pub(in crate::features::ai) fn text<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key)?.as_str().filter(|text| !text.is_empty())
}

pub(in crate::features::ai) fn number(value: &Value, key: &str) -> Option<f64> {
    value.get(key)?.as_f64().filter(|value| value.is_finite())
}

pub(in crate::features::ai) fn timestamp(value: &Value) -> Option<i64> {
    value
        .as_i64()
        .or_else(|| {
            chrono::DateTime::parse_from_rfc3339(value.as_str()?)
                .ok()
                .map(|date| date.timestamp_millis())
        })
        .filter(|time| *time > 0)
}

pub(in crate::features::ai) fn severity(status: Option<&str>, used: f64) -> Severity {
    match status.filter(|status| *status != "unknown") {
        Some("exhausted") => Severity::Exhausted,
        Some("ok") => Severity::Ok,
        Some(_) => Severity::High,
        None if used >= 100.0 => Severity::Exhausted,
        None => Severity::Ok,
    }
}

pub(in crate::features::ai) fn credits(value: &Value) -> Option<Credits> {
    let count = value.get("availableCount")?.as_u64()?;
    if count == 0 {
        return None;
    }
    let expires_at = value
        .get("credits")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|credit| text(credit, "status") == Some("available"))
        .filter_map(|credit| credit.get("expiresAt").and_then(timestamp))
        .min();
    Some(Credits {
        count,
        expires_at,
        next: None,
    })
}

pub(in crate::features::ai) fn percentage(used: f64) -> Result<(f64, f64), String> {
    if !used.is_finite() || used < 0.0 {
        return Err("Usage response contains an invalid quota amount".to_owned());
    }
    Ok((used, (100.0 - used).max(0.0)))
}
