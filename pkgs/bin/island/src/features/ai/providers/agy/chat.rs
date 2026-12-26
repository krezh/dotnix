use std::{
    path::Path,
    process::{Command, Stdio},
    thread,
};

use serde_json::Value;

use crate::features::ai::{
    chat::converse::{CHAT_ENV, Streamed},
    providers::agy::settings::AgyPermissions,
};

const WORDING_SETTINGS: &str = r#"{"toolPermission":"request-review","notifications":false,"permissions":{"deny":["command(*)","write_file(*)","read_file(*)","read_url(*)","execute_url(*)","download_url(*)","mcp(*)"]}}"#;

pub(in crate::features::ai) fn chat_settings(permissions: &AgyPermissions) -> String {
    serde_json::json!({
        "toolPermission": permissions.mode.as_str(),
        "notifications": false,
        "permissions": {
            "allow": permissions.allow,
            "ask": permissions.ask,
            "deny": permissions.deny,
        },
    })
    .to_string()
}

/// Parses `agy --output-format stream-json` NDJSON lines across turns.
#[derive(Default)]
pub(in crate::features::ai) struct AgyStream {
    last_response_step: Option<u64>,
}

impl AgyStream {
    pub(in crate::features::ai) fn parse(&mut self, line: &str) -> Vec<Streamed> {
        let Ok(value) = serde_json::from_str::<Value>(line) else {
            return Vec::new();
        };
        let text = |value: &Value, key: &str| {
            value
                .get(key)
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        };
        let mut out = Vec::new();
        match value.get("event").and_then(Value::as_str) {
            Some("init") => {
                if let Some(id) = text(&value, "conversation_id") {
                    out.push(Streamed::Session(id));
                }
            }
            Some("step_update") => {
                let Some(update) = value.get("step_update") else {
                    return out;
                };
                match text(update, "step_type").as_deref() {
                    Some("agent_response") => {
                        if let Some(delta) = text(update, "text_delta") {
                            let step_index = update.get("step_index").and_then(Value::as_u64);
                            if let (Some(prev), Some(curr)) = (self.last_response_step, step_index)
                                && prev != curr
                            {
                                out.push(Streamed::Paragraph);
                            }
                            if step_index.is_some() {
                                self.last_response_step = step_index;
                            }
                            out.push(Streamed::Text(delta));
                        }
                    }
                    Some("tool") => {
                        let name = text(update, "tool_name").or_else(|| {
                            update.get("tool_info").and_then(|info| text(info, "name"))
                        });
                        let Some(name) = name else {
                            return out;
                        };
                        match text(update, "state").as_deref() {
                            Some("ACTIVE") => out.push(Streamed::Tool(name)),
                            Some("DONE") => {
                                let params = update
                                    .get("tool_info")
                                    .and_then(|info| info.get("parameters"));
                                let on = params
                                    .and_then(|params| {
                                        ["query", "Query", "url", "Url"]
                                            .into_iter()
                                            .find_map(|key| text(params, key))
                                    })
                                    .unwrap_or_default();
                                out.push(Streamed::Used(name, on));
                            }
                            _ => {}
                        }
                    }
                    _ => {}
                }
            }
            Some("result") => {
                self.last_response_step = None;
                let Some(result) = value.get("result") else {
                    return out;
                };
                let status = text(result, "status");
                if status.as_deref() == Some("SUCCESS") {
                    if let Some(response) = text(result, "response") {
                        out.push(Streamed::Whole(response));
                    }
                    out.push(Streamed::Done(Ok(())));
                } else {
                    let message = text(result, "error").unwrap_or_else(|| match status {
                        Some(status) => format!("Antigravity cannot answer ({status})"),
                        None => "Antigravity cannot answer".to_owned(),
                    });
                    out.push(Streamed::Done(Err(message)));
                }
            }
            _ => {}
        }
        out
    }
}

/// One question as a line of `agy`'s `--input-format stream-json`.
pub(in crate::features::ai) fn question(text: &str) -> String {
    serde_json::json!({
        "event": "user",
        "message": { "content": text },
    })
    .to_string()
}

pub(in crate::features::ai) fn command(
    program: &str,
    model: &str,
    effort: &str,
    resume: Option<&str>,
    dir: &Path,
    system_prompt: &str,
    permissions: &AgyPermissions,
) -> Result<Command, String> {
    // agy loads workspace rules from GEMINI.md; it has no --system-prompt flag.
    std::fs::write(dir.join("GEMINI.md"), system_prompt)
        .map_err(|error| format!("cannot write chat instructions: {error}"))?;
    let agy_model = format!("{model}-{effort}");
    let settings = chat_settings(permissions);
    let mut command = Command::new(program);
    command
        .current_dir(dir)
        .env(CHAT_ENV, "1")
        .args([
            "--input-format",
            "stream-json",
            "--output-format",
            "stream-json",
            "--disable-slash-commands",
        ])
        .args(["--model", &agy_model])
        .args(["--settings", &settings]);
    if let Some(session) = resume {
        command.args(["--conversation", session]);
    }
    Ok(command)
}

pub(in crate::features::ai) fn forget(program: &str, session: &str) {
    let program = program.to_owned();
    let session = session.to_owned();
    let _ = thread::Builder::new()
        .name("ai-chat-clean".to_owned())
        .spawn(move || {
            let _ = Command::new(program)
                .args(["conversations", "clean", "--yes", &session])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        });
}

pub(in crate::features::ai) fn word(
    program: &str,
    dir: &Path,
    system_prompt: &str,
    schema: &str,
    prompt: &str,
) -> Result<String, String> {
    // Separate dir so agy doesn't pick up the chat's GEMINI.md instructions.
    let wording_dir = dir.join("wording");
    std::fs::create_dir_all(&wording_dir)
        .map_err(|error| format!("cannot make the wording folder: {error}"))?;
    let output = Command::new(program)
        .current_dir(&wording_dir)
        .env(CHAT_ENV, "1")
        .args(["-p", &format!("{system_prompt}\n\n{prompt}")])
        .args(["--model", "gemini-4-hydrogen-low"])
        .args(["--output-format", "json", "--json-schema", schema])
        .arg("--disable-slash-commands")
        .args(["--settings", WORDING_SETTINGS])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|error| format!("cannot start agy: {error}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    if let Some(id) = serde_json::from_str::<Value>(&stdout)
        .ok()
        .and_then(|value| value.get("conversation_id")?.as_str().map(str::to_owned))
        .filter(|id| !id.is_empty())
    {
        forget(program, &id);
    }
    Ok(stdout)
}

#[cfg(test)]
#[path = "chat_test.rs"]
mod tests;
