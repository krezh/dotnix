use std::{
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, ChildStdin, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

use crate::{
    features::ai::{
        providers,
        settings::{AgySettings, ClaudeSettings},
        state::Source,
    },
    sync,
};

/// Says only what a quick question needs, so a chat stays a chat.
const SYSTEM_PROMPT: &str = "You are answering a quick question in a small chat window on the \
user's desktop. Answer directly and briefly in Markdown. Use a fenced code block for commands \
or code. You can search the web and read web pages. Use them when the answer depends on \
something recent or version-specific, without announcing that you will. When you used them, \
mark each claim taken from a page with its number in brackets, such as [1], and end with a \
line saying Sources: followed by the pages in that order as a list of Markdown links.";

/// Marks the chat's own CLI process, so island's hooks leave it out of the sessions.
pub(in crate::features::ai) const CHAT_ENV: &str = "ISLAND_CHAT";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Backend {
    #[default]
    Claude,
    Agy,
}

impl Backend {
    pub fn source(self) -> Source {
        match self {
            Self::Claude => Source::Claude,
            Self::Agy => Source::Agy,
        }
    }

    fn program_name(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Agy => "agy",
        }
    }
}

/// What one line of a streaming JSON reply says.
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
    /// The model started using a tool, by its name.
    Tool(String),
    /// The model used a tool, by its name, on what it searched for or read.
    Used(String, String),
    /// The turn is over; an error says why it failed.
    Done(Result<(), String>),
}

/// One question as a line of `--input-format stream-json`.
pub fn question(backend: Backend, text: &str) -> String {
    match backend {
        Backend::Claude => providers::claude::chat::question(text),
        Backend::Agy => providers::agy::chat::question(text),
    }
}

/// A CLI chat process kept open for the whole conversation, which takes one question at a time.
#[derive(Clone)]
pub struct Running {
    backend: Backend,
    child: Arc<Mutex<Child>>,
    stdin: Arc<Mutex<Option<ChildStdin>>>,
    /// A question is waiting for its `result`.
    asking: Arc<AtomicBool>,
}

impl Running {
    pub fn ask(&self, text: &str) -> Result<(), String> {
        let name = self.backend.program_name();
        let mut stdin = sync::lock(&self.stdin);
        let stdin = stdin
            .as_mut()
            .ok_or_else(|| format!("{name} has stopped"))?;
        self.asking.store(true, Ordering::SeqCst);
        writeln!(stdin, "{}", question(self.backend, text))
            .and_then(|()| stdin.flush())
            .map_err(|error| {
                self.asking.store(false, Ordering::SeqCst);
                format!("cannot ask {name}: {error}")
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

/// Starts `program` for `backend` in `dir`, following up `resume` if given, waiting for
/// questions on its input. Each line it streams goes to `each` on a thread of its own; every
/// question ends with [`Streamed::Done`], also when the process stops before answering.
pub fn start(
    backend: Backend,
    claude: &ClaudeSettings,
    agy: &AgySettings,
    model: &str,
    effort: &str,
    resume: Option<&str>,
    dir: &Path,
    each: impl Fn(Streamed) + Send + 'static,
) -> Result<Running, String> {
    std::fs::create_dir_all(dir)
        .map_err(|error| format!("cannot make the chat folder: {error}"))?;
    let name = backend.program_name();
    let mut command = match backend {
        Backend::Claude => providers::claude::chat::command(
            &claude.command,
            model,
            effort,
            resume,
            dir,
            SYSTEM_PROMPT,
            &claude.permissions,
        ),
        Backend::Agy => providers::agy::chat::command(
            &agy.command,
            model,
            effort,
            resume,
            dir,
            SYSTEM_PROMPT,
            &agy.permissions,
        )?,
    };
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("cannot start {name}: {error}"))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| format!("{name} gave no output"))?;
    let stdin = child
        .stdin
        .take()
        .ok_or_else(|| format!("{name} takes no input"))?;
    let running = Running {
        backend,
        child: Arc::new(Mutex::new(child)),
        stdin: Arc::new(Mutex::new(Some(stdin))),
        asking: Arc::new(AtomicBool::new(false)),
    };
    let child = Arc::clone(&running.child);
    let asking = Arc::clone(&running.asking);
    thread::Builder::new()
        .name("ai-chat".to_owned())
        .spawn(move || {
            match backend {
                Backend::Claude => {
                    for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                        if let Some(streamed) = providers::claude::chat::parse(&line) {
                            if matches!(streamed, Streamed::Done(_)) {
                                asking.store(false, Ordering::SeqCst);
                            }
                            each(streamed);
                        }
                    }
                }
                Backend::Agy => {
                    let mut stream = providers::agy::chat::AgyStream::default();
                    for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                        for streamed in stream.parse(&line) {
                            if matches!(streamed, Streamed::Done(_)) {
                                asking.store(false, Ordering::SeqCst);
                            }
                            each(streamed);
                        }
                    }
                }
            }
            let _ = sync::lock(&child).wait();
            if asking.swap(false, Ordering::SeqCst) {
                let message = match backend {
                    Backend::Claude => "Claude stopped before answering",
                    Backend::Agy => "Antigravity stopped before answering",
                };
                each(Streamed::Done(Err(message.to_owned())));
            }
        })
        .map_err(|error| format!("cannot follow {name}: {error}"))?;
    Ok(running)
}

/// Removes what the backend saved of the conversation, so a chat leaves nothing behind.
pub fn forget(backend: Backend, program: &str, dir: &Path, session: &str) {
    match backend {
        Backend::Claude => providers::claude::chat::forget(dir, session),
        Backend::Agy => providers::agy::chat::forget(program, session),
    }
}
