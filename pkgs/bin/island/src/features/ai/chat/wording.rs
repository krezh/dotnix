use std::path::Path;

use serde_json::Value;

use super::converse::Backend;
use crate::features::ai::providers;

const SYSTEM_PROMPT: &str = "Each numbered line describes something going on on the user's \
desktop right now. For each, write one short, natural question the user might want to ask an \
assistant about it: under 80 characters, specific to what is described, in the same order. \
Return only the questions.";

const SCHEMA: &str = r#"{"type":"object","properties":{"questions":{"type":"array","items":{"type":"string"}}},"required":["questions"]}"#;

/// The lines the model is asked to word questions from.
pub fn prompt(abouts: &[String]) -> String {
    abouts
        .iter()
        .enumerate()
        .map(|(index, about)| format!("{}. {about}\n", index + 1))
        .collect()
}

/// The questions in the CLI's `--output-format json` answer, one for each of `count`.
pub fn questions(answer: &str, count: usize) -> Result<Vec<String>, String> {
    let value: Value = serde_json::from_str(answer)
        .map_err(|error| format!("cannot read the wording: {error}"))?;
    if value.get("is_error").and_then(Value::as_bool) == Some(true) {
        return Err("Claude cannot word the suggestions".to_owned());
    }
    if let Some(status) = value.get("status").and_then(Value::as_str)
        && status != "SUCCESS"
    {
        return Err("Antigravity cannot word the suggestions".to_owned());
    }
    let questions: Vec<String> = value
        .get("structured_output")
        .and_then(|output| output.get("questions"))
        .and_then(Value::as_array)
        .ok_or("the wording has no questions")?
        .iter()
        .filter_map(Value::as_str)
        .map(|question| question.trim().to_owned())
        .collect();
    if questions.len() != count || questions.iter().any(String::is_empty) {
        return Err("the wording does not match the suggestions".to_owned());
    }
    Ok(questions)
}

/// Asks a lightweight model on `backend` through `program` in `dir` for a question about each of
/// `abouts`. Blocks until it answers; it keeps nothing of the conversation.
pub fn word(
    backend: Backend,
    program: &str,
    dir: &Path,
    abouts: &[String],
) -> Result<Vec<String>, String> {
    let prompt = prompt(abouts);
    let stdout = match backend {
        Backend::Claude => {
            providers::claude::chat::word(program, dir, SYSTEM_PROMPT, SCHEMA, &prompt)?
        }
        Backend::Agy => providers::agy::chat::word(program, dir, SYSTEM_PROMPT, SCHEMA, &prompt)?,
    };
    questions(&stdout, abouts.len())
}

#[cfg(test)]
#[path = "wording_test.rs"]
mod tests;
