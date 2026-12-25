use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::Arc,
};

pub use super::converse::Backend;
use super::{
    asked::{Asked, Outcome},
    converse::{self, Running, Streamed, Which},
    kept::Kept,
};
use crate::{
    features::ai::{
        providers,
        settings::{AgySettings, ClaudeSettings},
    },
    launch::{self, Launch},
    paths, time,
};

/// A selectable chat model and the effort count it supports from [`EFFORTS`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Model {
    pub name: &'static str,
    pub alias: &'static str,
    pub backend: Backend,
    /// Model identifier passed to the backend (for `agy`, suffixed with `-{effort}`).
    pub slug: &'static str,
    pub efforts: usize,
}

/// Per-provider CLI executables and tool permissions for chat.
#[derive(Clone, Copy, Debug)]
pub struct Programs<'a> {
    pub claude: &'a ClaudeSettings,
    pub agy: &'a AgySettings,
}

impl<'a> Programs<'a> {
    pub fn for_backend(self, backend: Backend) -> &'a str {
        match backend {
            Backend::Claude => &self.claude.command,
            Backend::Agy => &self.agy.command,
        }
    }
}

pub const MODELS: [Model; 9] = [
    Model {
        name: "Haiku",
        alias: "haiku",
        backend: Backend::Claude,
        slug: "haiku",
        efforts: 5,
    },
    Model {
        name: "Sonnet",
        alias: "sonnet",
        backend: Backend::Claude,
        slug: "sonnet",
        efforts: 5,
    },
    Model {
        name: "Opus",
        alias: "opus",
        backend: Backend::Claude,
        slug: "opus",
        efforts: 5,
    },
    Model {
        name: "Hydrogen",
        alias: "hydrogen",
        backend: Backend::Agy,
        slug: "gemini-4-hydrogen",
        efforts: 4,
    },
    Model {
        name: "Helium",
        alias: "helium",
        backend: Backend::Agy,
        slug: "gemini-helium",
        efforts: 4,
    },
    Model {
        name: "Carbon",
        alias: "carbon",
        backend: Backend::Agy,
        slug: "gemini-4-carbon",
        efforts: 3,
    },
    Model {
        name: "Neon",
        alias: "neon",
        backend: Backend::Agy,
        slug: "gemini-4-neon",
        efforts: 4,
    },
    Model {
        name: "Sonnet 5.5",
        alias: "agy-sonnet",
        backend: Backend::Agy,
        slug: "claude-sonnet-5-5",
        efforts: 3,
    },
    Model {
        name: "Opus 5.5",
        alias: "agy-opus",
        backend: Backend::Agy,
        slug: "claude-opus-5-5",
        efforts: 3,
    },
];

/// Name and the level passed to `--effort` or appended to `agy` model slugs.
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
    pub(in crate::features::ai) searched: Vec<String>,
    pub(in crate::features::ai) read: usize,
}

impl Steps {
    fn add(&mut self, tool: &str, on: String) {
        match tool {
            "WebFetch" | "web_fetch" | "read_url_content" => self.read += 1,
            _ if !on.is_empty() => self.searched.push(on),
            _ => {}
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub(in crate::features::ai) steps: Steps,
    pub(in crate::features::ai) mine: bool,
    pub(in crate::features::ai) text: String,
    /// Into [`MODELS`]: the one asked, or the one answering.
    pub(in crate::features::ai) model: usize,
    /// Into [`EFFORTS`]: how hard it was asked to think.
    pub(in crate::features::ai) effort: usize,
    pub(in crate::features::ai) at: i64,
    /// How long a reply took, once it is done.
    pub(in crate::features::ai) took_ms: Option<i64>,
    /// A reply cut short with Stop.
    pub(in crate::features::ai) stopped: bool,
    /// What it asked you on its way, in order.
    pub(in crate::features::ai) asked: Vec<Asked>,
    /// How long it waited for your answers, which is not time it took.
    pub(in crate::features::ai) waited_ms: i64,
}

impl Line {
    /// What it says, with what it asked and was answered where that came.
    fn written(&self) -> String {
        let mut words = String::new();
        let mut from = 0;
        for asked in &self.asked {
            let to = asked.at.clamp(from, self.text.len());
            words.push_str(self.text[from..to].trim_end());
            words.push_str("\n\n");
            words.push_str(&asked.written());
            words.push('\n');
            from = to;
        }
        words.push_str(self.text[from..].trim());
        words.trim().to_owned()
    }

    /// Nothing it asked waits any longer.
    fn give_up(&mut self) {
        for asked in &mut self.asked {
            if asked.outcome == Outcome::Waiting {
                asked.outcome = Outcome::Unanswered;
            }
        }
    }
}

/// The chat as the panel shows it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chat {
    pub(in crate::features::ai) lines: Vec<Arc<Line>>,
    /// While a reply is on its way.
    pub(in crate::features::ai) busy: bool,
    /// What the model is doing with a tool, until it writes again.
    pub(in crate::features::ai) activity: Option<Cow<'static, str>>,
    /// What the reply on its way looked up before its first words.
    pub(in crate::features::ai) steps: Steps,
    pub(in crate::features::ai) model: usize,
    /// Into [`EFFORTS`]: how hard the next reply thinks.
    pub(in crate::features::ai) effort: usize,
    pub(in crate::features::ai) error: Option<String>,
    /// Questions worded about what is going on, by what they are about.
    pub(in crate::features::ai) worded: Arc<HashMap<String, String>>,
}

impl Chat {
    /// The question the reply on its way waits for you to answer.
    pub(in crate::features::ai) fn waiting(&self) -> Option<&Asked> {
        self.lines
            .last()
            .filter(|line| self.busy && !line.mine)?
            .asked
            .iter()
            .find(|asked| asked.outcome == Outcome::Waiting)
    }
}

/// The worker's side of the chat: the conversation to follow up, and the active backend process
/// answering it.
#[derive(Default)]
pub struct Conversation {
    session: Option<(Backend, String)>,
    kept: Kept,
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

pub(in crate::features::ai) fn folder() -> PathBuf {
    paths::runtime()
        .unwrap_or_else(std::env::temp_dir)
        .join("chat")
}

pub fn model(index: usize) -> Model {
    MODELS[index.min(MODELS.len() - 1)]
}

pub fn model_name(index: usize) -> &'static str {
    model(index).name
}

pub fn model_backend(index: usize) -> Backend {
    model(index).backend
}

pub fn effort_name(index: usize) -> &'static str {
    EFFORTS[index.min(EFFORTS.len() - 1)].0
}

/// What the overline says while a model uses `tool`: what it does for the web tools, and the
/// tool's own name in words for any other, without the server an MCP tool comes from.
pub fn activity(tool: &str) -> Cow<'static, str> {
    match tool {
        "WebSearch" | "web_search" | "search_web" => "searching the web".into(),
        "WebFetch" | "web_fetch" | "read_url_content" => "reading a page".into(),
        "AskUserQuestion" => "writing a question".into(),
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
            format!("<{who}>\n{}\n</{who}>\n", line.written())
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
        .position(|model| model.alias == alias || model.slug == alias)
        .unwrap_or(0)
}

pub fn effort_index(level: &str) -> usize {
    EFFORTS
        .iter()
        .position(|(_, known)| *known == level)
        .unwrap_or(0)
}

/// Ends the wait for what was asked as `id`; the next question waiting only starts to now.
fn settle(chat: &mut Chat, id: &str, outcome: Outcome) -> bool {
    let Some(line) = chat.lines.last_mut() else {
        return false;
    };
    let line = Arc::make_mut(line);
    let first = line
        .asked
        .iter()
        .position(|asked| asked.outcome == Outcome::Waiting);
    let Some(at) = line
        .asked
        .iter()
        .position(|asked| asked.id == id && asked.outcome == Outcome::Waiting)
    else {
        return false;
    };
    line.asked[at].outcome = outcome;
    // Only one shows at a time, so only that one's wait counts.
    if first == Some(at) {
        let now = time::now_ms();
        line.waited_ms += now - line.asked[at].since;
        for asked in &mut line.asked {
            if asked.outcome == Outcome::Waiting {
                asked.since = now;
            }
        }
    }
    true
}

impl Conversation {
    pub fn open(path: Option<PathBuf>, programs: Programs<'_>) -> Self {
        let mut conversation = Self {
            kept: Kept::open(path),
            ..Self::default()
        };
        conversation.forget(programs);
        conversation
    }

    fn forget(&mut self, programs: Programs<'_>) {
        self.session = None;
        for (backend, session) in self.kept.take() {
            converse::forget(backend, programs.for_backend(backend), &folder(), &session);
        }
    }

    /// `each` gets what streams back, with the run it belongs to.
    pub fn send(
        &mut self,
        chat: &mut Chat,
        programs: Programs<'_>,
        text: String,
        each: impl Fn(u64, Streamed) + Send + Sync + 'static,
    ) {
        if chat.busy || text.trim().is_empty() {
            return;
        }
        let model_idx = chat.model.min(MODELS.len() - 1);
        let chosen = MODELS[model_idx];
        let effort = chat.effort.min(chosen.efforts - 1);
        if self
            .session
            .as_ref()
            .is_some_and(|(backend, _)| *backend != chosen.backend)
        {
            self.end();
            self.forget(programs);
        }
        let asked = if self.session.is_none() {
            carried(&chat.lines, &text)
        } else {
            text.clone()
        };
        chat.error = None;
        chat.steps = Steps::default();
        chat.lines.push(Arc::new(Line {
            steps: Steps::default(),
            mine: true,
            text,
            model: model_idx,
            effort,
            at: time::now_ms(),
            took_ms: None,
            stopped: false,
            asked: Vec::new(),
            waited_ms: 0,
        }));
        let result = self
            .answering(programs, (model_idx, effort), each)
            .and_then(|running| running.ask(&asked));
        match result {
            Ok(()) => chat.busy = true,
            Err(error) => chat.error = Some(error),
        }
    }

    /// Asks your question at `index` again as `text`, dropping it and everything after it.
    /// Neither backend can truncate a saved session, so this starts a new one with earlier turns
    /// written into the question.
    pub fn edit(
        &mut self,
        chat: &mut Chat,
        programs: Programs<'_>,
        index: usize,
        text: String,
        each: impl Fn(u64, Streamed) + Send + Sync + 'static,
    ) {
        if chat.busy
            || text.trim().is_empty()
            || !chat.lines.get(index).is_some_and(|line| line.mine)
        {
            return;
        }
        chat.lines.truncate(index);
        self.end();
        self.forget(programs);
        self.send(chat, programs, text, each);
    }

    /// The process to ask: the running one, or a new one following up the conversation when
    /// there is none, it stopped, or it answers with another model or effort.
    fn answering(
        &mut self,
        programs: Programs<'_>,
        with: (usize, usize),
        each: impl Fn(u64, Streamed) + Send + Sync + 'static,
    ) -> Result<&Running, String> {
        let backend = MODELS[with.0].backend;
        let usable = self
            .running
            .as_ref()
            .is_some_and(|running| self.running_with == with && running.alive());
        if !usable {
            self.end();
            let run = self.run;
            let resume = self
                .session
                .as_ref()
                .filter(|(prev, _)| *prev == backend)
                .map(|(_, id)| id.as_str());
            let named = resume
                .is_none()
                .then(|| converse::new_id(backend))
                .flatten();
            if let Some(id) = &named {
                self.kept.add(backend, id);
            }
            let which = match (resume, &named) {
                (Some(id), _) => Which::Resume(id),
                (None, Some(id)) => Which::Named(id),
                (None, None) => Which::New,
            };
            let running = converse::start(
                backend,
                programs.claude,
                programs.agy,
                MODELS[with.0].slug,
                EFFORTS[with.1].1,
                which,
                &folder(),
                move |streamed| each(run, streamed),
            )?;
            self.running_with = with;
            self.running = Some(running);
        }
        self.running.as_ref().ok_or_else(|| {
            match backend {
                Backend::Claude => "claude is not running",
                Backend::Agy => "agy is not running",
            }
            .to_owned()
        })
    }

    /// Stops the process, so nothing it still sends counts.
    fn end(&mut self) {
        self.run += 1;
        if let Some(running) = self.running.take() {
            running.stop();
        }
    }

    pub fn can_rest(&self) -> bool {
        self.running.is_some() && self.session.is_some()
    }

    pub fn rest(&mut self) {
        self.end();
    }

    /// Asks the last question again, after its reply failed.
    pub fn retry(
        &mut self,
        chat: &mut Chat,
        programs: Programs<'_>,
        each: impl Fn(u64, Streamed) + Send + Sync + 'static,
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
        self.send(chat, programs, Arc::unwrap_or_clone(asked).text, each);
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
                asked: Vec::new(),
                waited_ms: 0,
            })
        };
        if matches!(
            streamed,
            Streamed::Text(_) | Streamed::Whole(_) | Streamed::Asked { .. } | Streamed::Done(_)
        ) {
            chat.activity = None;
        }
        match streamed {
            Streamed::Session(id) => {
                let backend = model_backend(self.running_with.0);
                self.kept.add(backend, &id);
                self.session = Some((backend, id));
            }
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
            Streamed::Whole(whole) => match chat.lines.last_mut() {
                Some(line) if replying => {
                    if line.text.is_empty() {
                        Arc::make_mut(line).text = whole;
                    }
                }
                _ => {
                    let line = reply(whole, chat);
                    chat.lines.push(line);
                }
            },
            Streamed::Asked {
                id,
                questions,
                input,
            } => {
                if !replying {
                    let line = reply(String::new(), chat);
                    chat.lines.push(line);
                }
                if let Some(line) = chat.lines.last_mut() {
                    let line = Arc::make_mut(line);
                    line.asked.push(Asked {
                        at: line.text.len(),
                        id,
                        questions,
                        input,
                        outcome: Outcome::Waiting,
                        since: time::now_ms(),
                    });
                }
            }
            Streamed::Withdrawn(id) => {
                settle(chat, &id, Outcome::Unanswered);
            }
            Streamed::Refused(_) => {}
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
                    let line = Arc::make_mut(line);
                    line.took_ms = Some((time::now_ms() - asked_at - line.waited_ms).max(0));
                    line.give_up();
                }
                if let Err(error) = result {
                    chat.error = Some(error);
                }
            }
        }
        true
    }

    /// Answers what the reply asked as `id`, with what was picked for each question, or turns it
    /// down with `None`. False when that no longer waits.
    pub fn answer(&mut self, chat: &mut Chat, id: &str, picked: Option<Vec<Vec<String>>>) -> bool {
        let Some(asked) = chat.waiting().filter(|asked| asked.id == id) else {
            return false;
        };
        if let Some(running) = &self.running {
            running.reply(providers::claude::chat::answer(
                id,
                &asked.input,
                &asked.questions,
                picked.as_deref(),
            ));
        }
        settle(
            chat,
            id,
            picked.map_or(Outcome::Declined, Outcome::Answered),
        )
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
            let line = Arc::make_mut(line);
            line.stopped = true;
            line.give_up();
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

    /// Gives the conversation to the backend CLI in `terminal`, to carry on there with your own
    /// settings and tools. The chat then clears without forgetting it.
    pub fn hand_off(&mut self, chat: &mut Chat, programs: Programs<'_>, terminal: &[String]) {
        if chat.busy {
            return;
        }
        let Some((backend, _)) = &self.session else {
            chat.error = Some("cannot continue in the terminal: nothing was asked yet".to_owned());
            return;
        };
        let program = programs.for_backend(*backend);
        let missing = terminal
            .first()
            .map(String::as_str)
            .into_iter()
            .chain([program])
            .find(|program| launch::resolve(program).is_none());
        if let Some(missing) = missing {
            chat.error = Some(format!(
                "cannot continue in the terminal: {missing} is not installed"
            ));
            return;
        }
        let Some((backend, session)) = self.session.take() else {
            return;
        };
        self.end();
        self.kept.remove(&session);
        self.forget(programs);
        let mut argv = terminal.to_vec();
        let (id, name) = match backend {
            Backend::Claude => {
                argv.extend([
                    programs.claude.command.clone(),
                    "--resume".to_owned(),
                    session,
                ]);
                ("claude-chat", "Claude Code")
            }
            Backend::Agy => {
                argv.extend([
                    programs.agy.command.clone(),
                    "--conversation".to_owned(),
                    session,
                ]);
                ("agy-chat", "Antigravity")
            }
        };
        launch::spawn(Launch {
            id: id.to_owned(),
            name: name.to_owned(),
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

    /// Stops any reply and forgets the conversation, here and in the backend's own files.
    pub fn clear(&mut self, chat: &mut Chat, programs: Programs<'_>) {
        self.end();
        self.forget(programs);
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
