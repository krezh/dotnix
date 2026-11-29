use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::Arc,
};

use super::converse::{self, Running, Streamed};
use crate::{
    launch::{self, Launch},
    paths, time,
};

/// Name and the alias Claude Code takes.
pub const MODELS: [(&str, &str); 3] = [("Haiku", "haiku"), ("Sonnet", "sonnet"), ("Opus", "opus")];

/// Name and the level Claude Code's `--effort` takes.
pub const EFFORTS: [(&str, &str); 5] = [
    ("Low", "low"),
    ("Medium", "medium"),
    ("High", "high"),
    ("Extra high", "xhigh"),
    ("Max", "max"),
];

/// What a reply looked up on its way.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Steps {
    pub(super) searched: Vec<String>,
    pub(super) read: usize,
}

impl Steps {
    fn add(&mut self, tool: &str, on: String) {
        match tool {
            "WebFetch" | "web_fetch" => self.read += 1,
            _ if !on.is_empty() => self.searched.push(on),
            _ => {}
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub(super) steps: Steps,
    pub(super) mine: bool,
    pub(super) text: String,
    /// Into [`MODELS`]: the one asked, or the one answering.
    pub(super) model: usize,
    /// Into [`EFFORTS`]: how hard it was asked to think.
    pub(super) effort: usize,
    pub(super) at: i64,
    /// How long a reply took, once it is done.
    pub(super) took_ms: Option<i64>,
    /// A reply cut short with Stop.
    pub(super) stopped: bool,
}

/// The chat as the panel shows it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chat {
    pub(super) lines: Vec<Arc<Line>>,
    /// While a reply is on its way.
    pub(super) busy: bool,
    /// What Claude is doing with a tool, until it writes again.
    pub(super) activity: Option<Cow<'static, str>>,
    /// What the reply on its way looked up before its first words.
    pub(super) steps: Steps,
    pub(super) model: usize,
    /// Into [`EFFORTS`]: how hard the next reply thinks.
    pub(super) effort: usize,
    pub(super) error: Option<String>,
    /// Questions Claude worded about what is going on, by what they are about.
    pub(super) worded: Arc<HashMap<String, String>>,
}

/// The worker's side of the chat: the conversation to follow up, and the Claude Code process
/// answering it.
#[derive(Default)]
pub struct Conversation {
    session: Option<String>,
    /// Counts each process started, so what a stopped one still sends is ignored.
    run: u64,
    running: Option<Running>,
    /// Into [`MODELS`] and [`EFFORTS`]: what the running process answers with.
    running_with: (usize, usize),
    /// What questions were asked to be worded about, so each is asked once.
    wording: HashSet<String>,
}

/// How many worded questions are kept before they start over.
const WORDED_KEPT: usize = 64;

pub(super) fn folder() -> PathBuf {
    paths::runtime()
        .unwrap_or_else(std::env::temp_dir)
        .join("chat")
}

pub fn model_name(index: usize) -> &'static str {
    MODELS[index.min(MODELS.len() - 1)].0
}

pub fn effort_name(index: usize) -> &'static str {
    EFFORTS[index.min(EFFORTS.len() - 1)].0
}

/// What the overline says while Claude uses `tool`: what it does for the web tools, and the
/// tool's own name in words for any other, without the server an MCP tool comes from.
pub fn activity(tool: &str) -> Cow<'static, str> {
    match tool {
        "WebSearch" | "web_search" => "searching the web".into(),
        "WebFetch" | "web_fetch" => "reading a page".into(),
        _ => {
            let name = tool.rsplit("__").next().unwrap_or(tool);
            let mut words = String::new();
            let mut last: Option<char> = None;
            for char in name.chars() {
                let breaks = char == '_'
                    || char == '-'
                    || (char.is_uppercase() && last.is_some_and(char::is_lowercase));
                if breaks && !words.is_empty() && !words.ends_with(' ') {
                    words.push(' ');
                }
                if char != '_' && char != '-' {
                    words.extend(char.to_lowercase());
                }
                last = Some(char);
            }
            let words = words.trim();
            if words.is_empty() {
                "using a tool".into()
            } else {
                format!("using {words}").into()
            }
        }
    }
}

/// `question`, after the conversation so far written out, for a new conversation to carry on.
pub fn carried(lines: &[Arc<Line>], question: &str) -> String {
    if lines.is_empty() {
        return question.to_owned();
    }
    let turns: String = lines
        .iter()
        .map(|line| {
            let who = if line.mine { "user" } else { "assistant" };
            format!("<{who}>\n{}\n</{who}>\n", line.text.trim())
        })
        .collect();
    format!(
        "This carries on from an earlier conversation, which went:\n\n<conversation>\n{turns}\
         </conversation>\n\n{question}"
    )
}

pub fn model_index(alias: &str) -> usize {
    MODELS
        .iter()
        .position(|(_, known)| *known == alias)
        .unwrap_or(1)
}

pub fn effort_index(level: &str) -> usize {
    EFFORTS
        .iter()
        .position(|(_, known)| *known == level)
        .unwrap_or(0)
}

impl Conversation {
    /// `each` gets what streams back, with the run it belongs to.
    pub fn send(
        &mut self,
        chat: &mut Chat,
        program: &str,
        text: String,
        each: impl Fn(u64, Streamed) + Send + 'static,
    ) {
        let asked = text.clone();
        self.send_as(chat, program, text, &asked, each);
    }

    /// Asks your question at `index` again as `text`, dropping it and everything after it.
    /// Claude Code cannot cut its saved conversation at a turn, so this starts a new one with the
    /// turns before written into the question.
    pub fn edit(
        &mut self,
        chat: &mut Chat,
        program: &str,
        index: usize,
        text: String,
        each: impl Fn(u64, Streamed) + Send + 'static,
    ) {
        if chat.busy
            || text.trim().is_empty()
            || !chat.lines.get(index).is_some_and(|line| line.mine)
        {
            return;
        }
        chat.lines.truncate(index);
        self.end();
        if let Some(session) = self.session.take() {
            converse::forget(&folder(), &session);
        }
        let asked = carried(&chat.lines, &text);
        self.send_as(chat, program, text, &asked, each);
    }

    /// Shows `text` as your question and asks Claude `asked`.
    fn send_as(
        &mut self,
        chat: &mut Chat,
        program: &str,
        text: String,
        asked: &str,
        each: impl Fn(u64, Streamed) + Send + 'static,
    ) {
        if chat.busy || text.trim().is_empty() {
            return;
        }
        let model = chat.model.min(MODELS.len() - 1);
        let effort = chat.effort.min(EFFORTS.len() - 1);
        chat.error = None;
        chat.steps = Steps::default();
        chat.lines.push(Arc::new(Line {
            steps: Steps::default(),
            mine: true,
            text: text.clone(),
            model,
            effort,
            at: time::now_ms(),
            took_ms: None,
            stopped: false,
        }));
        let asked = self
            .answering(program, (model, effort), each)
            .and_then(|running| running.ask(asked));
        match asked {
            Ok(()) => chat.busy = true,
            Err(error) => chat.error = Some(error),
        }
    }

    /// The process to ask: the running one, or a new one following up the conversation when
    /// there is none, it stopped, or it answers with another model or effort.
    fn answering(
        &mut self,
        program: &str,
        with: (usize, usize),
        each: impl Fn(u64, Streamed) + Send + 'static,
    ) -> Result<&Running, String> {
        let usable = self
            .running
            .as_ref()
            .is_some_and(|running| self.running_with == with && running.alive());
        if !usable {
            self.end();
            let run = self.run;
            let running = converse::start(
                program,
                MODELS[with.0].1,
                EFFORTS[with.1].1,
                self.session.as_deref(),
                &folder(),
                move |streamed| each(run, streamed),
            )?;
            self.running_with = with;
            self.running = Some(running);
        }
        self.running
            .as_ref()
            .ok_or_else(|| "claude is not running".to_owned())
    }

    /// Stops the process, so nothing it still sends counts.
    fn end(&mut self) {
        self.run += 1;
        if let Some(running) = self.running.take() {
            running.stop();
        }
    }

    /// Asks the last question again, after its reply failed.
    pub fn retry(
        &mut self,
        chat: &mut Chat,
        program: &str,
        each: impl Fn(u64, Streamed) + Send + 'static,
    ) {
        if chat.busy || chat.error.is_none() {
            return;
        }
        if chat.lines.last().is_some_and(|line| !line.mine) {
            chat.lines.pop();
        }
        let Some(asked) = chat.lines.pop().filter(|line| line.mine) else {
            return;
        };
        self.send(chat, program, Arc::unwrap_or_clone(asked).text, each);
    }

    /// False for what a stopped reply still sends.
    pub fn streamed(&mut self, chat: &mut Chat, run: u64, streamed: Streamed) -> bool {
        if run != self.run {
            return false;
        }
        let replying = chat.lines.last().is_some_and(|line| !line.mine);
        let reply = |text: String, chat: &mut Chat| {
            Arc::new(Line {
                steps: std::mem::take(&mut chat.steps),
                mine: false,
                text,
                model: chat.lines.last().map_or(chat.model, |line| line.model),
                effort: chat.lines.last().map_or(chat.effort, |line| line.effort),
                at: time::now_ms(),
                took_ms: None,
                stopped: false,
            })
        };
        if matches!(
            streamed,
            Streamed::Text(_) | Streamed::Whole(_) | Streamed::Done(_)
        ) {
            chat.activity = None;
        }
        match streamed {
            Streamed::Session(id) => self.session = Some(id),
            Streamed::Tool(tool) => chat.activity = Some(activity(&tool)),
            Streamed::Used(tool, on) => match chat.lines.last_mut() {
                Some(line) if replying => Arc::make_mut(line).steps.add(&tool, on),
                _ => chat.steps.add(&tool, on),
            },
            Streamed::Paragraph => {
                if let Some(line) = chat.lines.last_mut()
                    && replying
                    && !line.text.trim().is_empty()
                    && !line.text.ends_with("\n\n")
                {
                    Arc::make_mut(line).text.push_str("\n\n");
                }
            }
            Streamed::Text(more) => match chat.lines.last_mut() {
                Some(line) if replying => Arc::make_mut(line).text.push_str(&more),
                _ => {
                    let line = reply(more, chat);
                    chat.lines.push(line);
                }
            },
            // Only when nothing arrived piece by piece.
            Streamed::Whole(whole) => {
                if !replying {
                    let line = reply(whole, chat);
                    chat.lines.push(line);
                }
            }
            Streamed::Done(result) => {
                chat.busy = false;
                let asked_at = chat
                    .lines
                    .iter()
                    .rev()
                    .find(|line| line.mine)
                    .map(|line| line.at);
                if let (Some(line), Some(asked_at)) = (chat.lines.last_mut(), asked_at)
                    && !line.mine
                {
                    Arc::make_mut(line).took_ms = Some(time::now_ms() - asked_at);
                }
                if let Err(error) = result {
                    chat.error = Some(error);
                }
            }
        }
        true
    }

    /// Stops the reply on its way, keeping what it wrote so far; the next question follows up
    /// the same conversation.
    pub fn stop(&mut self, chat: &mut Chat) {
        if !chat.busy {
            return;
        }
        self.end();
        chat.busy = false;
        chat.activity = None;
        chat.steps = Steps::default();
        if let Some(line) = chat.lines.last_mut()
            && !line.mine
        {
            Arc::make_mut(line).stopped = true;
        }
    }

    /// Of `abouts`, those no question was asked to be worded about yet, now marked as asked.
    pub fn to_word(&mut self, abouts: Vec<String>) -> Vec<String> {
        if self.wording.len() > WORDED_KEPT {
            self.wording.clear();
        }
        abouts
            .into_iter()
            .filter(|about| self.wording.insert(about.clone()))
            .collect()
    }

    /// Keeps the questions worded about `abouts`, in order.
    pub fn worded(&mut self, chat: &mut Chat, abouts: Vec<String>, questions: Vec<String>) {
        let worded = Arc::make_mut(&mut chat.worded);
        if worded.len() > WORDED_KEPT {
            worded.clear();
        }
        worded.extend(abouts.into_iter().zip(questions));
    }

    /// Gives the conversation to Claude Code in `terminal`, to carry on there with your own
    /// settings and tools. The chat then clears without forgetting it.
    pub fn hand_off(&mut self, chat: &mut Chat, program: &str, terminal: &[String]) {
        if chat.busy {
            return;
        }
        let Some(session) = self.session.take() else {
            chat.error = Some("cannot continue in the terminal: nothing was asked yet".to_owned());
            return;
        };
        self.end();
        let mut argv = terminal.to_vec();
        argv.extend([program.to_owned(), "--resume".to_owned(), session]);
        launch::spawn(Launch {
            id: "claude-chat".to_owned(),
            name: "Claude Code".to_owned(),
            argv,
            directory: Some(folder()),
        });
        *chat = Chat {
            model: chat.model,
            effort: chat.effort,
            worded: chat.worded.clone(),
            ..Chat::default()
        };
    }

    /// Stops any reply and forgets the conversation, here and in Claude Code's own files.
    pub fn clear(&mut self, chat: &mut Chat) {
        self.end();
        if let Some(session) = self.session.take() {
            converse::forget(&folder(), &session);
        }
        *chat = Chat {
            model: chat.model,
            effort: chat.effort,
            worded: chat.worded.clone(),
            ..Chat::default()
        };
    }
}

#[cfg(test)]
#[path = "conversation_test.rs"]
mod tests;
