//! Questions the model asks in the middle of a reply: where in it they came, and what became of
//! them.

use std::{fmt::Write as _, sync::Arc};

use serde_json::Value;

use crate::features::ai::sessions::session::Question;

#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Waiting,
    /// What was picked or typed for each question, in order; nothing for one skipped.
    Answered(Vec<Vec<String>>),
    /// Turned down, so the model carried on without.
    Declined,
    /// The reply ended before there was an answer.
    Unanswered,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Asked {
    /// How much of the reply came before it, in bytes.
    pub(in crate::features::ai) at: usize,
    /// What its answer goes back under.
    pub(in crate::features::ai) id: String,
    pub(in crate::features::ai) questions: Arc<Vec<Question>>,
    /// As sent, echoed back with the answers.
    pub(in crate::features::ai) input: Value,
    pub(in crate::features::ai) outcome: Outcome,
    /// When it started to wait.
    pub(in crate::features::ai) since: i64,
}

impl Asked {
    /// In words, for a new conversation to know what was asked and answered.
    pub(super) fn written(&self) -> String {
        let mut words = String::new();
        for (index, question) in self.questions.iter().enumerate() {
            let answer = match &self.outcome {
                Outcome::Answered(answers) => answers
                    .get(index)
                    .filter(|answer| !answer.is_empty())
                    .map_or_else(|| "skipped".to_owned(), |answer| answer.join(", ")),
                Outcome::Waiting | Outcome::Declined | Outcome::Unanswered => {
                    "not answered".to_owned()
                }
            };
            let _ = writeln!(words, "[Asked: {} Answer: {answer}]", question.text);
        }
        words
    }
}
