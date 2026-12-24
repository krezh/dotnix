//! Reading the text of iCalendar values and parameters.

use icalendar::Property;

pub fn unquoted(value: &str) -> &str {
    value.trim().trim_matches('"').trim()
}

/// A parameter without its quotes; `None` when empty.
pub fn parameter<'a>(property: &'a Property, name: &str) -> Option<&'a str> {
    let value = unquoted(property.params().get(name)?.value());
    (!value.is_empty()).then_some(value)
}

/// What the crate leaves escaped, such as a parameter: `\n`, `\,`, `\;` and `\\` read.
pub fn unescaped(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(char) = chars.next() {
        if char != '\\' {
            out.push(char);
            continue;
        }
        match chars.next() {
            Some('n' | 'N') => out.push('\n'),
            Some(other @ ('\\' | ',' | ';')) => out.push(other),
            Some(other) => out.extend(['\\', other]),
            None => out.push('\\'),
        }
    }
    out
}

/// Its lines joined with commas, such as an address over several; `None` when empty.
pub fn one_line(value: &str) -> Option<String> {
    let lines: Vec<&str> = value
        .lines()
        .map(|line| line.trim().trim_end_matches(',').trim_end())
        .filter(|line| !line.is_empty())
        .collect();
    (!lines.is_empty()).then(|| lines.join(", "))
}

#[cfg(test)]
#[path = "values_test.rs"]
mod tests;
