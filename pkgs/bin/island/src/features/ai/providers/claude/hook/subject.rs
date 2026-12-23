use serde_json::Value;

use crate::features::ai::sessions::session::{LineKind, LiveLine};

const MOST_LINES: usize = 400;
const MOST_IN_LINE: usize = 2000;

fn lines(text: &str, kind: LineKind) -> impl Iterator<Item = LiveLine> {
    text.lines().map(move |line| LiveLine {
        number: None,
        text: line.to_owned(),
        kind,
    })
}

fn field<'a>(input: &'a Value, key: &str) -> &'a str {
    input.get(key).and_then(Value::as_str).unwrap_or_default()
}

fn change(edit: &Value) -> impl Iterator<Item = LiveLine> {
    lines(field(edit, "old_string"), LineKind::Removed)
        .chain(lines(field(edit, "new_string"), LineKind::Added))
}

fn arguments(input: &Value, said: &[&str]) -> Vec<LiveLine> {
    let Some(fields) = input.as_object() else {
        return Vec::new();
    };
    fields
        .iter()
        .filter(|(name, value)| !said.contains(&name.as_str()) && !value.is_null())
        .flat_map(|(name, value)| {
            let value = match value {
                Value::String(text) => text.clone(),
                Value::Array(_) | Value::Object(_) => {
                    serde_json::to_string_pretty(value).unwrap_or_default()
                }
                other => other.to_string(),
            };
            let separator = if value.contains('\n') { '\n' } else { ' ' };
            lines(&format!("{name}:{separator}{value}"), LineKind::Same).collect::<Vec<_>>()
        })
        .collect()
}

fn bounded(mut all: Vec<LiveLine>) -> Vec<LiveLine> {
    for line in &mut all {
        if line.text.len() > MOST_IN_LINE {
            let kept = line.text.floor_char_boundary(MOST_IN_LINE);
            let left = line.text[kept..].chars().count();
            line.text.truncate(kept);
            line.text.push_str(&format!("… {left} more characters"));
        }
    }
    let more = all.len().saturating_sub(MOST_LINES);
    if more > 0 {
        all.truncate(MOST_LINES);
        all.extend(lines(&format!("… {more} more lines"), LineKind::Same));
    }
    all
}

pub fn subject(tool: &str, input: &Value) -> Vec<LiveLine> {
    let (head, body, said): (&str, Vec<LiveLine>, &[&str]) = match tool {
        "Bash" => (
            "command",
            Vec::new(),
            &["command", "description", "timeout"],
        ),
        "WebFetch" => ("url", Vec::new(), &["url"]),
        "Read" => ("file_path", Vec::new(), &["file_path"]),
        "ExitPlanMode" => ("plan", Vec::new(), &["plan"]),
        "Write" => (
            "file_path",
            lines(field(input, "content"), LineKind::Added).collect(),
            &["file_path", "content"],
        ),
        "NotebookEdit" => (
            "notebook_path",
            lines(field(input, "new_source"), LineKind::Added).collect(),
            &["notebook_path", "new_source"],
        ),
        "Edit" => (
            "file_path",
            change(input).collect(),
            &["file_path", "old_string", "new_string"],
        ),
        "MultiEdit" => (
            "file_path",
            input
                .get("edits")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .flat_map(change)
                .collect(),
            &["file_path", "edits"],
        ),
        _ => ("", Vec::new(), &["description"]),
    };
    let mut all: Vec<LiveLine> = lines(field(input, head), LineKind::Same).collect();
    all.extend(arguments(input, said));
    all.extend(body);
    bounded(all)
}

#[cfg(test)]
#[path = "subject_test.rs"]
mod tests;
