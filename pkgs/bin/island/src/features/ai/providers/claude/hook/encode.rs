use serde_json::{Map, Value, json};

use crate::features::ai::sessions::{
    asking::always,
    session::{Answer, Ask, Question, Request},
};

/// The question tool's `input` with what was picked for each question.
pub fn answered(input: &Value, questions: &[Question], picked: &[Vec<String>]) -> Value {
    let answers: Map<String, Value> = questions
        .iter()
        .zip(picked)
        .filter(|(_, labels)| !labels.is_empty())
        .map(|(question, labels)| (question.text.clone(), labels.join(", ").into()))
        .collect();
    let mut updated = input.as_object().cloned().unwrap_or_default();
    updated.insert("answers".to_owned(), Value::Object(answers));
    Value::Object(updated)
}

/// What the waiting hook prints for Claude Code: a decision, or nothing, which leaves the question
/// to the terminal.
pub fn answer(request: &Request, answer: &Answer) -> String {
    let output = match (&request.ask, answer) {
        (_, Answer::Terminal) => return String::new(),
        (
            Ask::Permission {
                tool,
                input,
                suggestion,
                ..
            },
            Answer::Allow | Answer::Always | Answer::Deny,
        ) => {
            let mut decision = Map::new();
            let behavior = if *answer == Answer::Deny {
                "deny"
            } else {
                "allow"
            };
            decision.insert("behavior".to_owned(), behavior.into());
            if *answer != Answer::Deny && tool == "ExitPlanMode" {
                decision.insert("updatedInput".to_owned(), input.clone());
            }
            match answer {
                Answer::Always => {
                    if let Some(rule) = suggestion.as_ref().filter(|rule| always(rule).is_some()) {
                        decision.insert("updatedPermissions".to_owned(), json!([rule]));
                    }
                }
                Answer::Deny => {
                    decision.insert("message".to_owned(), "Denied from island.".into());
                }
                _ => {}
            }
            json!({
                "hookSpecificOutput": {
                    "hookEventName": "PermissionRequest",
                    "decision": decision,
                }
            })
        }
        (Ask::Questions { questions, input }, Answer::Picked(picked)) => {
            json!({
                "hookSpecificOutput": {
                    "hookEventName": "PreToolUse",
                    "permissionDecision": "allow",
                    "updatedInput": answered(input, questions, picked),
                }
            })
        }
        // An answer that does not fit the request leaves it to the terminal.
        _ => return String::new(),
    };
    output.to_string()
}

#[cfg(test)]
#[path = "encode_test.rs"]
mod tests;
