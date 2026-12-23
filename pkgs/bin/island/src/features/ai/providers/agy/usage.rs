use serde_json::Value;

use crate::features::ai::providers::dispatch::{TIMEOUT, percentage, severity, text, timestamp};
use crate::{
    features::ai::state::{Freshness, Limit, Provider, Source, SourceReport},
    run, time,
};

const PROVIDER_ID: &str = "google-antigravity";
const PROVIDER_NAME: &str = "Google Antigravity";
const HOUR_MS: i64 = 60 * 60 * 1000;
const DAY_MS: i64 = 24 * HOUR_MS;

pub(in crate::features::ai) fn fetch(program: &str) -> Result<SourceReport, String> {
    let output = run::output(program, &["usage", "--json"], TIMEOUT)?;
    if !output.success {
        return Err(match output.code {
            Some(code) => format!("agy usage failed (exit {code})"),
            None => "agy usage was interrupted".to_owned(),
        });
    }
    let value = serde_json::from_str(&output.stdout)
        .map_err(|_| "agy usage returned invalid JSON".to_owned())?;
    let account = signed_in_account(program);
    parse(&value, &account, time::now_ms())
}

fn signed_in_account(program: &str) -> String {
    let Ok(output) = run::output(program, &["login", "--status"], TIMEOUT) else {
        return String::new();
    };
    if !output.success {
        return String::new();
    }
    parse_login_status(&output.stdout).unwrap_or_default()
}

fn parse_login_status(stdout: &str) -> Option<String> {
    let line = stdout
        .lines()
        .map(str::trim)
        .find_map(|line| line.strip_prefix("Signed in as "))?;
    let account = line
        .split_once(" (")
        .map_or(line, |(email, _)| email)
        .trim_end_matches('.')
        .trim();
    (!account.is_empty()).then(|| account.to_owned())
}

fn parse(value: &Value, account: &str, now: i64) -> Result<SourceReport, String> {
    if !value.is_object() {
        return Err(invalid_report());
    }
    if let Some(status) = text(value, "status")
        && status != "SUCCESS"
    {
        let detail = value.get("error").and_then(|error| {
            error
                .as_str()
                .filter(|s| !s.is_empty())
                .or_else(|| text(error, "message"))
        });
        return Err(detail.map_or_else(|| format!("agy usage failed ({status})"), str::to_owned));
    }
    let data = value
        .pointer("/command/data")
        .filter(|value| value.is_object())
        .ok_or_else(|| "agy usage response has no quota data".to_owned())?;
    let groups = optional_array(data, "groups")?;
    let mut limits: Vec<Limit> = Vec::new();
    for group in groups {
        if !group.is_object() {
            return Err(invalid_report());
        }
        let group_name = text(group, "name").unwrap_or("");
        for raw in optional_array(group, "buckets")? {
            if let Some(limit) = parse_bucket(raw, group_name)?
                && !limits.iter().any(|existing| existing.id == limit.id)
            {
                limits.push(limit);
            }
        }
    }
    if limits.is_empty() {
        return Ok(SourceReport::default());
    }
    let id_account = if account.is_empty() {
        "default"
    } else {
        account
    };
    let id =
        serde_json::to_string(&["agy", PROVIDER_ID, id_account]).map_err(|_| invalid_report())?;
    Ok(SourceReport {
        providers: vec![Provider {
            source: Source::Agy,
            id,
            provider_id: PROVIDER_ID.to_owned(),
            name: PROVIDER_NAME.to_owned(),
            account: account.to_owned(),
            plan: String::new(),
            limits,
            credits: None,
            fetched_at: now,
            freshness: Freshness::Fresh,
        }],
        issues: Vec::new(),
    })
}

fn optional_array<'a>(object: &'a Value, key: &str) -> Result<&'a [Value], String> {
    match object.get(key) {
        None | Some(Value::Null) => Ok(&[]),
        Some(value) => value
            .as_array()
            .map(Vec::as_slice)
            .ok_or_else(invalid_report),
    }
}

fn parse_bucket(raw: &Value, group_name: &str) -> Result<Option<Limit>, String> {
    if !raw.is_object() {
        return Err(invalid_report());
    }
    // agy omits remaining_fraction for unavailable or count-only buckets.
    let Some(fraction_val) = raw
        .get("remaining_fraction")
        .filter(|value| !value.is_null())
    else {
        return Ok(None);
    };
    let fraction = fraction_val
        .as_f64()
        .filter(|value| value.is_finite())
        .ok_or_else(invalid_amount)?;
    let fraction = if (1.0..1.01).contains(&fraction) {
        1.0
    } else {
        fraction
    };
    let (used, remaining) = percentage((1.0 - fraction) * 100.0)?;
    let id = text(raw, "id").ok_or_else(invalid_report)?;
    let window = text(raw, "window");
    let duration_ms = window.and_then(window_duration);
    let resets_at = raw.get("reset_time").and_then(timestamp);
    let label = bucket_label(group_name, window, text(raw, "name"), id);
    Ok(Some(Limit {
        id: id.to_owned(),
        label,
        used,
        remaining,
        resets_at,
        duration_ms,
        severity: severity(None, used),
        exhausts_at: None,
        expected: None,
        live_at: None,
    }))
}

fn window_duration(window: &str) -> Option<i64> {
    match window {
        "5h" | "5_hour" | "five_hour" | "five-hour" => Some(5 * HOUR_MS),
        "daily" | "24h" | "1d" => Some(DAY_MS),
        "weekly" | "7d" | "seven_day" | "seven-day" => Some(7 * DAY_MS),
        "monthly" | "30d" => Some(30 * DAY_MS),
        _ => {
            if let Some(hours) = window.strip_suffix('h') {
                hours
                    .parse::<i64>()
                    .ok()
                    .filter(|&n| n > 0)
                    .and_then(|n| n.checked_mul(HOUR_MS))
            } else if let Some(days) = window.strip_suffix('d') {
                days.parse::<i64>()
                    .ok()
                    .filter(|&n| n > 0)
                    .and_then(|n| n.checked_mul(DAY_MS))
            } else {
                None
            }
        }
    }
}

fn strip_suffix_ignore_case<'a>(value: &'a str, suffix: &str) -> Option<&'a str> {
    let split = value.len().checked_sub(suffix.len())?;
    let (head, tail) = value.split_at_checked(split)?;
    tail.eq_ignore_ascii_case(suffix).then_some(head)
}

fn bucket_label(
    group_name: &str,
    window: Option<&str>,
    bucket_name: Option<&str>,
    id: &str,
) -> String {
    let trimmed_group = group_name.trim();
    let group = strip_suffix_ignore_case(trimmed_group, " models")
        .unwrap_or(trimmed_group)
        .replace(" and ", " & ");
    let win = match window {
        Some("weekly" | "7d" | "seven_day" | "seven-day") => "Weekly".to_owned(),
        Some("5h" | "5_hour" | "five_hour" | "five-hour") => "5 Hour".to_owned(),
        Some("daily" | "24h" | "1d") => "Daily".to_owned(),
        Some("monthly" | "30d") => "Monthly".to_owned(),
        _ => match bucket_name {
            Some(name) => {
                let name = name.trim();
                [" limit remaining", " remaining", " limit"]
                    .into_iter()
                    .find_map(|suffix| strip_suffix_ignore_case(name, suffix))
                    .unwrap_or(name)
                    .trim()
                    .to_owned()
            }
            None => window.unwrap_or(id).to_owned(),
        },
    };
    if group.is_empty() {
        win
    } else {
        format!("{group} · {win}")
    }
}

fn invalid_report() -> String {
    "agy usage response contains an invalid report".to_owned()
}

fn invalid_amount() -> String {
    "agy usage response has a quota without a usable remaining fraction".to_owned()
}

#[cfg(test)]
#[path = "usage_test.rs"]
mod tests;
