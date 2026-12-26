use super::super::login::Login;
use super::super::runtime::Request;
use super::source::{Link, Outcome, Parsed};
use crate::features::notice::Reply;

pub enum Message {
    Request(Request),
    Fetched {
        key: String,
        generation: u64,
        outcome: Outcome,
    },
    Checked {
        number: u64,
        link: Link,
        task: Task,
        outcome: Result<Parsed, String>,
    },
    /// The files of a calendar on this machine changed.
    Touched(String),
    Pasted(Result<String, String>),
    Woke,
    Online,
    Reply(Reply),
    /// The settings changed.
    Reloaded,
}

/// What a link is checked for.
pub enum Task {
    Add {
        name: String,
        color: Option<&'static str>,
        otherwise: &'static str,
    },
    Edit {
        /// The calendar's.
        key: String,
        name: String,
        every: Option<u32>,
        login: Option<Login>,
    },
}
