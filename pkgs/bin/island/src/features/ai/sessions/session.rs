use std::sync::Arc;

use serde_json::Value;

/// One Claude Code session, as its hooks report it.
#[derive(Clone, Debug, PartialEq)]
pub struct Session {
    pub(in crate::features::ai) id: String,
    /// The last part of its working directory.
    pub(in crate::features::ai) project: String,
    pub(in crate::features::ai) cwd: String,
    pub(in crate::features::ai) model: String,
    pub(in crate::features::ai) mode: String,
    pub(in crate::features::ai) activity: Activity,
    /// What it is doing now, such as "Editing overview.rs".
    pub(in crate::features::ai) doing: String,
    /// Each prompt with what it led to, oldest first.
    pub(in crate::features::ai) history: Vec<Exchange>,
    /// Numbers each step, so a step's view keeps its own animation.
    pub(in crate::features::ai) seq: u64,
    pub(in crate::features::ai) started_at: i64,
    pub(in crate::features::ai) active_at: i64,
}

#[cfg(test)]
impl Session {
    /// The exchange going on now, or the last one.
    pub(in crate::features::ai) fn current(&self) -> Option<&Exchange> {
        self.history.last()
    }

    pub(in crate::features::ai) fn reply(&self) -> &str {
        self.current()
            .map_or("", |exchange| exchange.reply.as_str())
    }
}

/// One prompt, the steps it led to, and the reply that ended it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Exchange {
    pub(in crate::features::ai) prompt: String,
    pub(in crate::features::ai) steps: Vec<Step>,
    pub(in crate::features::ai) reply: String,
    /// From the session's `seq` as the prompt and the reply came, so what arrives later is told
    /// from what was already there.
    pub(in crate::features::ai) seq: u64,
    pub(in crate::features::ai) reply_seq: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineKind {
    Same,
    Added,
    Removed,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LiveLine {
    pub(in crate::features::ai) number: Option<u32>,
    pub(in crate::features::ai) text: String,
    pub(in crate::features::ai) kind: LineKind,
}

/// A step as the session view follows it.
#[derive(Clone, Debug, PartialEq)]
pub enum Live {
    /// Lines of a file it read.
    Reading { file: String, lines: Vec<LiveLine> },
    /// A change to a file, as a diff.
    Editing { file: String, lines: Vec<LiveLine> },
    /// A command, and the end of what it printed once it finished.
    Running {
        command: String,
        output: Vec<String>,
        done: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Activity {
    Waiting,
    Working,
    Idle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepState {
    Done,
    Now,
    Waiting,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub(in crate::features::ai) verb: String,
    pub(in crate::features::ai) target: String,
    pub(in crate::features::ai) state: StepState,
    /// What it read, changed or ran, to follow.
    pub(in crate::features::ai) live: Option<Live>,
    /// From the session's `seq`; a new one when its view changes, so it animates afresh.
    pub(in crate::features::ai) seq: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Question {
    pub(in crate::features::ai) header: String,
    pub(in crate::features::ai) text: String,
    pub(in crate::features::ai) multi: bool,
    /// Label and description.
    pub(in crate::features::ai) options: Vec<(String, String)>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    Permission {
        tool: String,
        /// All it would run or change, such as the command or a diff.
        subject: Vec<LiveLine>,
        /// Why, when the tool says.
        reason: String,
        /// The first rule Claude Code suggests, as it sent it, for Always.
        suggestion: Option<Value>,
        /// The tool's input as sent, to know the call once it has run.
        input: Value,
    },
    Questions {
        questions: Arc<Vec<Question>>,
        /// The tool's input as sent, echoed back with the answers.
        input: Value,
    },
}

/// Something a session waits on you for.
#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    pub(in crate::features::ai) id: u64,
    pub(in crate::features::ai) session: String,
    pub(in crate::features::ai) project: String,
    pub(in crate::features::ai) ask: Ask,
    pub(in crate::features::ai) received_at: i64,
    /// Moves later by the time it was held.
    pub(in crate::features::ai) expires_at: i64,
    /// The time it was given as it came, which its countdown bar is a part of.
    pub(in crate::features::ai) lifetime: i64,
}

/// Sent to the islands rather than kept in the state.
pub enum Event {
    /// The requests waiting now, by id, so each island shows or drops their pop-ups.
    Requests(Vec<u64>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    Allow,
    Always,
    Deny,
    /// Labels picked for each question, in order.
    Picked(Vec<Vec<String>>),
    /// Leave it to the terminal, as when nobody answers in time.
    Terminal,
}
