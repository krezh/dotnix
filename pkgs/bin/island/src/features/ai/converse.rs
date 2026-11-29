use std::{
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

use crate::{paths, sync};
use serde_json::Value;

/// Says only what a quick question needs, so a chat stays a chat.
const SYSTEM_PROMPT: &str = "You are answering a quick question in a small chat window on the \
user's desktop. Answer directly and briefly in Markdown. Use a fenced code block for commands \
or code. You can search the web and read web pages. Use them when the answer depends on \
something recent or version-specific, without announcing that you will. When you used them, \
mark each claim taken from a page with its number in brackets, such as [1], and end with a \
line saying Sources: followed by the pages in that order as a list of Markdown links.";

/// The tools the chat may use, all of which only read the web.
const TOOLS: &str = "WebSearch,WebFetch";

/// Marks the chat's own Claude Code process, so island's hooks leave it out of the sessions.
pub const CHAT_ENV: &str = "ISLAND_CHAT";

/// What one line of `claude -p --output-format stream-json` says.
#[derive(Debug, PartialEq)]
pub enum Streamed {
    /// The conversation's id, for a follow-up to resume it.
    Session(String),
    /// More of the reply as it arrives.
    Text(String),
    /// The whole reply at once, when nothing arrived piece by piece.
    Whole(String),
    /// A new block of text starts, which may follow text from before a tool.
    Paragraph,
    /// Claude started using a tool, by its name.
    Tool(String),
    /// Claude used a tool, by its name, on what it searched for or read.
    Used(String, String),
    /// The turn is over; an error says why it failed.
    Done(Result<(), String>),
}

pub fn parse(line: &str) -> Option<Streamed> {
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

/// One question as a line of `--input-format stream-json`.
pub fn question(text: &str) -> String {
    serde_json::json!({
        "type": "user",
        "message": { "role": "user", "content": text },
        "parent_tool_use_id": null,
    })
    .to_string()
}

/// A Claude Code process kept open for the whole chat, which takes one question at a time.
#[derive(Clone)]
pub struct Running {
    child: Arc<Mutex<Child>>,
    stdin: Arc<Mutex<Option<ChildStdin>>>,
    /// A question is waiting for its `result`.
    asking: Arc<AtomicBool>,
}

impl Running {
    pub fn ask(&self, text: &str) -> Result<(), String> {
        let mut stdin = sync::lock(&self.stdin);
        let stdin = stdin.as_mut().ok_or("claude has stopped")?;
        self.asking.store(true, Ordering::SeqCst);
        writeln!(stdin, "{}", question(text))
            .and_then(|()| stdin.flush())
            .map_err(|error| {
                self.asking.store(false, Ordering::SeqCst);
                format!("cannot ask claude: {error}")
            })
    }

    pub fn alive(&self) -> bool {
        matches!(sync::lock(&self.child).try_wait(), Ok(None))
    }

    pub fn stop(&self) {
        sync::lock(&self.stdin).take();
        let _ = sync::lock(&self.child).kill();
    }
}

/// Starts `program -p` (Claude Code) in `dir`, following up `resume` if given, waiting for
/// questions on its input. Each line it streams goes to `each` on a thread of its own; every
/// question ends with [`Streamed::Done`], also when the process stops before answering.
pub fn start(
    program: &str,
    model: &str,
    effort: &str,
    resume: Option<&str>,
    dir: &Path,
    each: impl Fn(Streamed) + Send + 'static,
) -> Result<Running, String> {
    std::fs::create_dir_all(dir)
        .map_err(|error| format!("cannot make the chat folder: {error}"))?;
    let mut command = Command::new(program);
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
        .args(["--tools", TOOLS, "--allowedTools", TOOLS])
        .args([
            "--permission-prompts",
            "none",
            "--strict-mcp-config",
            "--setting-sources",
            "",
        ])
        .args(["--system-prompt", SYSTEM_PROMPT])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    if let Some(session) = resume {
        command.args(["--resume", session]);
    }
    let mut child = command
        .spawn()
        .map_err(|error| format!("cannot start claude: {error}"))?;
    let stdout = child.stdout.take().ok_or("claude gave no output")?;
    let stdin = child.stdin.take().ok_or("claude takes no input")?;
    let running = Running {
        child: Arc::new(Mutex::new(child)),
        stdin: Arc::new(Mutex::new(Some(stdin))),
        asking: Arc::new(AtomicBool::new(false)),
    };
    let child = Arc::clone(&running.child);
    let asking = Arc::clone(&running.asking);
    thread::Builder::new()
        .name("ai-chat".to_owned())
        .spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if let Some(streamed) = parse(&line) {
                    if matches!(streamed, Streamed::Done(_)) {
                        asking.store(false, Ordering::SeqCst);
                    }
                    each(streamed);
                }
            }
            let _ = sync::lock(&child).wait();
            if asking.swap(false, Ordering::SeqCst) {
                each(Streamed::Done(Err(
                    "Claude stopped before answering".to_owned()
                )));
            }
        })
        .map_err(|error| format!("cannot follow claude: {error}"))?;
    Ok(running)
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
pub fn project_folder(dir: &Path) -> String {
    dir.to_string_lossy().replace(['/', '.'], "-")
}

/// Removes what Claude Code saved of the conversation, so a chat leaves nothing behind. The
/// project folder goes too, with what Claude Code keeps beside its conversations, once no other
/// conversation is left in it, such as one carried on in a terminal.
pub fn forget(dir: &Path, session: &str) {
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

#[cfg(test)]
#[path = "converse_test.rs"]
mod tests;
