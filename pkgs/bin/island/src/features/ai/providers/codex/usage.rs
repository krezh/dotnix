use std::{
    io::{self, BufRead, BufReader, Write},
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc::{self, Receiver, RecvTimeoutError},
    thread,
    time::Instant,
};

use serde_json::{Value, json};

use crate::features::ai::providers::dispatch::{
    TIMEOUT, number, percentage, severity, text, timestamp,
};
use crate::{
    features::ai::state::{Credits, Freshness, Limit, Provider, Source, SourceReport},
    time,
};

const PROVIDER_ID: &str = "openai-codex";
const PROVIDER_NAME: &str = "OpenAI Codex";
const MINUTE_MS: i64 = 60 * 1000;
const DAY_MINS: i64 = 24 * 60;
const WEEK_MINS: i64 = 7 * DAY_MINS;
const SECONDS_CUTOFF: i64 = 10_000_000_000;

struct AppServer {
    program: String,
    child: Child,
    stdin: Option<ChildStdin>,
    lines: Receiver<io::Result<String>>,
    deadline: Instant,
}

impl AppServer {
    fn start(program: &str) -> Result<Self, String> {
        let mut child = Command::new(program)
            .args(["app-server", "--listen", "stdio://"])
            .env("ISLAND_AI_USAGE", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| format!("cannot launch {program}: {error}"))?;
        let Some(stdin) = child.stdin.take() else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("{program} failed: missing stdin"));
        };
        let Some(stdout) = child.stdout.take() else {
            drop(stdin);
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("{program} failed: missing stdout"));
        };
        let (sender, lines) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                if sender.send(line).is_err() {
                    break;
                }
            }
        });
        Ok(Self {
            program: program.to_owned(),
            child,
            stdin: Some(stdin),
            lines,
            deadline: Instant::now() + TIMEOUT,
        })
    }

    fn send(&mut self, message: &Value) -> Result<(), String> {
        let Some(stdin) = self.stdin.as_mut() else {
            return Err("codex app-server stdin closed".to_owned());
        };
        writeln!(stdin, "{message}")
            .and_then(|()| stdin.flush())
            .map_err(|error| format!("cannot write to {}: {error}", self.program))
    }

    fn call(
        &mut self,
        id: u64,
        method: &str,
        params: Value,
    ) -> Result<Result<Value, String>, String> {
        self.send(&json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        }))?;
        loop {
            let remaining = self.deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(format!("{} timed out", self.program));
            }
            let line = match self.lines.recv_timeout(remaining) {
                Ok(Ok(line)) => line,
                Ok(Err(error)) => return Err(format!("{} failed: {error}", self.program)),
                Err(RecvTimeoutError::Timeout) => {
                    return Err(format!("{} timed out", self.program));
                }
                Err(RecvTimeoutError::Disconnected) => {
                    return Err("codex app-server exited before responding".to_owned());
                }
            };
            let Ok(value) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            if value.get("id").and_then(Value::as_u64) != Some(id) {
                continue;
            }
            if let Some(error) = value.get("error") {
                let message = text(error, "message")
                    .unwrap_or("request failed")
                    .to_owned();
                return Ok(Err(message));
            }
            let result = value.get("result").cloned().ok_or_else(invalid_report)?;
            return Ok(Ok(result));
        }
    }
}

impl Drop for AppServer {
    fn drop(&mut self) {
        self.stdin.take();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub(in crate::features::ai) fn fetch(program: &str) -> Result<SourceReport, String> {
    let mut server = AppServer::start(program)?;
    let init = server.call(
        1,
        "initialize",
        json!({
            "clientInfo": {
                "name": "island",
                "version": env!("CARGO_PKG_VERSION"),
            },
        }),
    )?;
    if let Err(message) = init {
        return Err(format!("codex app-server initialize failed: {message}"));
    }
    server.send(&json!({
        "jsonrpc": "2.0",
        "method": "initialized",
        "params": {},
    }))?;

    let account = match server.call(2, "account/read", json!({ "refreshToken": false }))? {
        Ok(value) => value,
        Err(message) => return Err(rpc_error(&message)),
    };
    if let Some(kind) = account_kind(&account) {
        if kind != "chatgpt" {
            return Ok(SourceReport::default());
        }
    } else {
        return Err("No Codex ChatGPT login; run codex login to sign in".to_owned());
    }

    let limits = match server.call(3, "account/rateLimits/read", Value::Null)? {
        Ok(value) => value,
        Err(message) => return Err(rpc_error(&message)),
    };
    parse(&account, &limits, time::now_ms())
}

fn account_kind(account: &Value) -> Option<&str> {
    account
        .get("account")
        .filter(|value| value.is_object())
        .and_then(|value| text(value, "type"))
}

fn rpc_error(message: &str) -> String {
    let lower = message.to_ascii_lowercase();
    if lower.contains("401")
        || lower.contains("unauthorized")
        || lower.contains("refresh token")
        || lower.contains("sign in")
    {
        return "Codex ChatGPT login expired or was rejected; run codex login to sign in"
            .to_owned();
    }
    if lower.contains("429") || lower.contains("rate limit") {
        return "Codex usage API is rate limited; wait before refreshing again".to_owned();
    }
    let summary = message
        .split("; content-type=")
        .next()
        .unwrap_or(message)
        .lines()
        .next()
        .unwrap_or("")
        .trim();
    if summary.is_empty() {
        "Codex usage request failed".to_owned()
    } else {
        summary.to_owned()
    }
}

fn epoch_ms(value: &Value) -> Option<i64> {
    if let Some(raw) = value.as_i64().filter(|raw| *raw > 0) {
        return if raw < SECONDS_CUTOFF {
            raw.checked_mul(1000)
        } else {
            Some(raw)
        };
    }
    timestamp(value)
}

fn parse(account: &Value, limits: &Value, now: i64) -> Result<SourceReport, String> {
    if !limits.is_object() {
        return Err(invalid_report());
    }
    let account_obj = account.get("account").filter(|value| value.is_object());
    if let Some(kind) = account_obj.and_then(|obj| text(obj, "type"))
        && kind != "chatgpt"
    {
        return Ok(SourceReport::default());
    }

    let email = account_obj.and_then(|obj| text(obj, "email"));
    let workspace = account_obj.and_then(|obj| text(obj, "workspaceName"));
    let mut plan = account_obj
        .and_then(|obj| text(obj, "planType"))
        .filter(|plan| *plan != "unknown")
        .unwrap_or("");

    let snapshots = collect_snapshots(limits)?;
    if plan.is_empty() {
        plan = snapshots
            .iter()
            .find_map(|(_, snapshot)| text(snapshot, "planType").filter(|plan| *plan != "unknown"))
            .unwrap_or("");
    }

    let mut parsed_limits = Vec::new();
    for (map_key, snapshot) in snapshots {
        if !snapshot.is_object() {
            return Err(invalid_report());
        }
        let bucket_id = text(snapshot, "limitId").unwrap_or(map_key);
        let limit_name = text(snapshot, "limitName");
        for slot in ["primary", "secondary"] {
            let Some(window) = snapshot.get(slot).filter(|value| !value.is_null()) else {
                continue;
            };
            let limit = parse_window(window, bucket_id, limit_name, slot)?;
            if !parsed_limits
                .iter()
                .any(|existing: &Limit| existing.id == limit.id)
            {
                parsed_limits.push(limit);
            }
        }
    }

    let reset_credits = limits
        .get("rateLimitResetCredits")
        .filter(|value| !value.is_null())
        .and_then(parse_credits);

    if parsed_limits.is_empty() && reset_credits.is_none() {
        return Ok(SourceReport::default());
    }

    let account_id = text(limits, "accountId")
        .or_else(|| text(account, "userId"))
        .or(email)
        .unwrap_or("default");
    let display_account = email
        .or(workspace)
        .or_else(|| text(limits, "accountId"))
        .unwrap_or("");
    let id =
        serde_json::to_string(&["codex", PROVIDER_ID, account_id]).map_err(|_| invalid_report())?;

    Ok(SourceReport {
        providers: vec![Provider {
            source: Source::Codex,
            id,
            provider_id: PROVIDER_ID.to_owned(),
            name: PROVIDER_NAME.to_owned(),
            account: display_account.to_owned(),
            plan: plan.to_owned(),
            limits: parsed_limits,
            credits: reset_credits,
            fetched_at: now,
            freshness: Freshness::Fresh,
        }],
        issues: Vec::new(),
    })
}

fn collect_snapshots(limits: &Value) -> Result<Vec<(&str, &Value)>, String> {
    if let Some(by_id) = limits
        .get("rateLimitsByLimitId")
        .filter(|value| !value.is_null())
    {
        let map = by_id.as_object().ok_or_else(invalid_report)?;
        if !map.is_empty() {
            let mut entries: Vec<(&str, &Value)> = map
                .iter()
                .map(|(key, value)| (key.as_str(), value))
                .collect();
            // Keep the main `codex` pool first, followed by model-specific pools in key order.
            entries.sort_by(|(left, _), (right, _)| {
                let left_main = left.eq_ignore_ascii_case("codex");
                let right_main = right.eq_ignore_ascii_case("codex");
                right_main.cmp(&left_main).then_with(|| left.cmp(right))
            });
            return Ok(entries);
        }
    }
    let single = limits
        .get("rateLimits")
        .filter(|value| value.is_object())
        .ok_or_else(invalid_report)?;
    Ok(vec![("codex", single)])
}

fn parse_window(
    window: &Value,
    bucket_id: &str,
    limit_name: Option<&str>,
    slot: &str,
) -> Result<Limit, String> {
    if !window.is_object() {
        return Err(invalid_report());
    }
    let used_percent = number(window, "usedPercent").ok_or_else(invalid_amount)?;
    let (used, remaining) = percentage(used_percent)?;
    let duration_mins = window
        .get("windowDurationMins")
        .and_then(Value::as_i64)
        .filter(|mins| *mins > 0);
    let duration_ms = duration_mins.and_then(|mins| mins.checked_mul(MINUTE_MS));
    let resets_at = window.get("resetsAt").and_then(epoch_ms);
    let slug = window_slug(duration_mins, slot);
    let is_default = bucket_id.eq_ignore_ascii_case("codex");
    let id = if is_default {
        slug.to_owned()
    } else {
        format!("{bucket_id}:{slug}")
    };
    let win_label = window_label(duration_mins, slot);
    let label = if is_default {
        win_label
    } else {
        let prefix = limit_name
            .map(str::trim)
            .filter(|name| !name.is_empty() && !name.eq_ignore_ascii_case("codex"))
            .unwrap_or(bucket_id);
        format!("{prefix} · {win_label}")
    };
    Ok(Limit {
        id,
        label,
        used,
        remaining,
        resets_at,
        duration_ms,
        severity: severity(None, used),
        exhausts_at: None,
        expected: None,
        live_at: None,
    })
}

fn window_slug(duration_mins: Option<i64>, slot: &str) -> &'static str {
    match duration_mins {
        Some(300) => "five_hour",
        Some(DAY_MINS) => "daily",
        Some(WEEK_MINS) => "seven_day",
        _ if slot == "primary" => "primary",
        _ => "secondary",
    }
}

fn window_label(duration_mins: Option<i64>, slot: &str) -> String {
    match duration_mins {
        Some(300) => "5 Hour".to_owned(),
        Some(DAY_MINS) => "Daily".to_owned(),
        Some(WEEK_MINS) => "Weekly".to_owned(),
        Some(mins) if mins % DAY_MINS == 0 => format!("{} Day", mins / DAY_MINS),
        Some(mins) if mins % 60 == 0 => format!("{} Hour", mins / 60),
        Some(mins) => format!("{mins}m"),
        None if slot == "primary" => "Primary".to_owned(),
        None => "Secondary".to_owned(),
    }
}

fn parse_credits(value: &Value) -> Option<Credits> {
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
        .filter_map(|credit| credit.get("expiresAt").and_then(epoch_ms))
        .min();
    Some(Credits {
        count,
        expires_at,
        next: None,
    })
}

fn invalid_report() -> String {
    "codex usage response contains an invalid report".to_owned()
}

fn invalid_amount() -> String {
    "codex usage response has a quota without a usable percentage".to_owned()
}

#[cfg(test)]
#[path = "usage_test.rs"]
mod tests;
