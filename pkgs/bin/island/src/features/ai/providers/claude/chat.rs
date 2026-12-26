use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::Arc,
};

use serde_json::{Value, json};

use super::hook;

use crate::{
    features::ai::{
        chat::converse::{CHAT_ENV, Streamed, Which},
        providers::claude::settings::ClaudePermissions,
        sessions::session::Question,
    },
    paths,
};

/// The tool Claude asks questions with.
const ASKS: &str = "AskUserQuestion";

/// Parses one line of `claude -p --output-format stream-json`.
pub(in crate::features::ai) fn parse(line: &str) -> Option<Streamed> {
    let value: Value = serde_json::from_str(line).ok()?;
    let text = |value: &Value, key: &str| value.get(key).and_then(Value::as_str).map(str::to_owned);
    match value.get("type")?.as_str()? {
        "system" if text(&value, "subtype").as_deref() == Some("init") => {
            Some(Streamed::Session(text(&value, "session_id")?))
        }
        "stream_event" => {
            let event = value.get("event")?;
            match text(event, "type")?.as_str() {
                "content_block_start" => {
                    let block = event.get("content_block")?;
                    match text(block, "type")?.as_str() {
                        "text" => Some(Streamed::Paragraph),
                        "tool_use" | "server_tool_use" => text(block, "name").map(Streamed::Tool),
                        _ => None,
                    }
                }
                "content_block_delta" => {
                    let delta = event.get("delta")?;
                    (text(delta, "type").as_deref() == Some("text_delta"))
                        .then(|| text(delta, "text"))
                        .flatten()
                        .map(Streamed::Text)
                }
                _ => None,
            }
        }
        "assistant" => {
            let content = value.get("message")?.get("content")?.as_array()?;
            if let Some(tool) = content
                .iter()
                .find(|part| text(part, "type").as_deref() == Some("tool_use"))
            {
                let on = tool
                    .get("input")
                    .and_then(|input| text(input, "query").or_else(|| text(input, "url")))
                    .unwrap_or_default();
                return Some(Streamed::Used(text(tool, "name")?, on));
            }
            let whole: String = content
                .iter()
                .filter(|part| text(part, "type").as_deref() == Some("text"))
                .filter_map(|part| text(part, "text"))
                .collect();
            (!whole.is_empty()).then_some(Streamed::Whole(whole))
        }
        "control_request" => {
            let id = text(&value, "request_id")?;
            let request = value.get("request")?;
            if text(request, "subtype")? != "can_use_tool" {
                return Some(Streamed::Refused(unsupported(&id)));
            }
            // Only a question is for you to decide: any other tool is allowed by the settings or
            // not at all.
            if text(request, "tool_name")? != ASKS {
                return Some(Streamed::Refused(deny(
                    &id,
                    "This chat does not allow that tool.",
                )));
            }
            let input = request.get("input").cloned().unwrap_or_default();
            let questions = hook::questions(&input);
            Some(if questions.is_empty() {
                Streamed::Refused(deny(
                    &id,
                    "The question cannot be shown. Carry on with your best guess, and say what you \
                     assumed.",
                ))
            } else {
                Streamed::Asked {
                    id,
                    questions: Arc::new(questions),
                    input,
                }
            })
        }
        "control_cancel_request" => text(&value, "request_id").map(Streamed::Withdrawn),
        "result" => {
            let failed = value
                .get("is_error")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            Some(Streamed::Done(if failed {
                Err(text(&value, "result").unwrap_or_else(|| "Claude cannot answer".to_owned()))
            } else {
                Ok(())
            }))
        }
        _ => None,
    }
}

fn control(id: &str, response: &Value) -> String {
    json!({
        "type": "control_response",
        "response": { "subtype": "success", "request_id": id, "response": response },
    })
    .to_string()
}

fn deny(id: &str, message: &str) -> String {
    control(id, &json!({ "behavior": "deny", "message": message }))
}

fn unsupported(id: &str) -> String {
    json!({
        "type": "control_response",
        "response": { "subtype": "error", "request_id": id, "error": "not supported" },
    })
    .to_string()
}

/// What was picked for each of the `questions` asked as `id`, as a line of Claude's input; `None`
/// turns them down.
pub(in crate::features::ai) fn answer(
    id: &str,
    input: &Value,
    questions: &[Question],
    picked: Option<&[Vec<String>]>,
) -> String {
    match picked {
        Some(picked) => control(
            id,
            &json!({
                "behavior": "allow",
                "updatedInput": hook::answered(input, questions, picked),
            }),
        ),
        None => deny(
            id,
            "The user chose not to answer. Carry on with your best guess, and say what you assumed.",
        ),
    }
}

/// Whether the settings let Claude ask questions.
pub(in crate::features::ai) fn asks(permissions: &ClaudePermissions) -> bool {
    let named = |rules: &[String], name: &str| rules.iter().any(|rule| rule == name);
    (named(&permissions.tools, ASKS) || named(&permissions.tools, "default"))
        && !named(&permissions.deny, ASKS)
}

/// One question as a line of Claude's `--input-format stream-json`.
pub(in crate::features::ai) fn question(text: &str) -> String {
    json!({
        "type": "user",
        "message": { "role": "user", "content": text },
        "parent_tool_use_id": null,
    })
    .to_string()
}

pub(in crate::features::ai) fn command(
    program: &str,
    model: &str,
    effort: &str,
    which: Which<'_>,
    dir: &Path,
    system_prompt: &str,
    permissions: &ClaudePermissions,
) -> Command {
    let mut command = Command::new(program);
    let tools = permissions.tools.join(",");
    command
        .current_dir(dir)
        .env(CHAT_ENV, "1")
        .arg("-p")
        .args([
            "--input-format",
            "stream-json",
            "--output-format",
            "stream-json",
            "--include-partial-messages",
            "--verbose",
        ])
        .args(["--model", model, "--effort", effort])
        .args(["--tools", &tools]);
    for rule in &permissions.allow {
        command.args(["--allowedTools", rule.as_str()]);
    }
    for rule in &permissions.deny {
        command.args(["--disallowedTools", rule.as_str()]);
    }
    command
        .args([
            "--permission-prompt-tool",
            "stdio",
            "--strict-mcp-config",
            "--setting-sources",
            "",
        ])
        .args(["--system-prompt", system_prompt]);
    match which {
        Which::New => {}
        Which::Named(session) => {
            command.args(["--session-id", session]);
        }
        Which::Resume(session) => {
            command.args(["--resume", session]);
        }
    }
    command
}

fn config_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(dir) = std::env::var_os("CLAUDE_CONFIG_DIR") {
        dirs.push(PathBuf::from(dir));
    }
    if let Some(dir) = std::env::var_os("XDG_CONFIG_HOME") {
        dirs.push(PathBuf::from(dir).join("claude"));
    }
    if let Some(home) = paths::home() {
        dirs.push(home.join(".config/claude"));
        dirs.push(home.join(".claude"));
    }
    dirs
}

/// Claude Code keeps a project's sessions in a folder named after its path.
pub(in crate::features::ai) fn project_folder(dir: &Path) -> String {
    dir.to_string_lossy().replace(['/', '.'], "-")
}

/// Removes what Claude Code saved of the conversation, and the project folder once empty.
pub(in crate::features::ai) fn forget(dir: &Path, session: &str) {
    let folder = project_folder(dir);
    for config in config_dirs() {
        let project = config.join("projects").join(&folder);
        let _ = std::fs::remove_file(project.join(format!("{session}.jsonl")));
        let _ = std::fs::remove_dir_all(project.join(session));
        if !holds_conversations(&project) {
            let _ = std::fs::remove_dir_all(&project);
        }
    }
}

fn holds_conversations(project: &Path) -> bool {
    std::fs::read_dir(project).is_ok_and(|entries| {
        entries
            .flatten()
            .any(|entry| entry.path().extension().is_some_and(|ext| ext == "jsonl"))
    })
}

pub(in crate::features::ai) fn word(
    program: &str,
    dir: &Path,
    system_prompt: &str,
    schema: &str,
    prompt: &str,
) -> Result<String, String> {
    std::fs::create_dir_all(dir)
        .map_err(|error| format!("cannot make the chat folder: {error}"))?;
    let output = Command::new(program)
        .current_dir(dir)
        .env(CHAT_ENV, "1")
        .args(["-p", prompt])
        .args(["--model", "haiku", "--effort", "low"])
        .args(["--output-format", "json", "--json-schema", schema])
        .args([
            "--tools",
            "",
            "--strict-mcp-config",
            "--setting-sources",
            "",
        ])
        .args(["--no-session-persistence", "--permission-prompts", "none"])
        .args(["--system-prompt", system_prompt])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|error| format!("cannot start claude: {error}"))?;
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(test)]
#[path = "chat_test.rs"]
mod tests;
