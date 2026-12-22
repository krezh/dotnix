//! A text field that wraps onto more lines as you type, such as a message to send, with a send
//! button inside it at its end that can turn into a stop button while an answer is on its way.

use std::path::PathBuf;

use crate::panel::SharedString;

use crate::{components::list, key::Key, panel::Handler, secret::SecretString};

pub const CARET: &str = "▏";

pub struct InputView {
    pub text: SharedString,
    pub placeholder: SharedString,
    /// The most lines it grows to; past that the oldest scroll out of view.
    pub max_lines: usize,
    pub send_glyph: Option<PathBuf>,
    /// `None` while there is nothing to send, or sending has to wait.
    pub on_send: Option<Handler>,
    /// A beam runs round the field while what was sent is being answered.
    pub busy: bool,
    /// While `busy`, the send button turns into a stop button that calls this.
    pub on_stop: Option<Handler>,
    /// Typing goes here, so the caret shows; one of several fields may not have it.
    pub focused: bool,
    /// Clicked, such as to take the typing from another field.
    pub on_focus: Option<Handler>,
}

/// A dot for each character, for a field whose text must not reach the drawing.
pub fn masked(text: &str) -> SharedString {
    "•".repeat(text.chars().count()).into()
}

/// Text a field can edit.
pub trait Editable {
    fn text(&self) -> &str;
    fn append(&mut self, text: &str);
    fn keep(&mut self, len: usize);
}

impl Editable for String {
    fn text(&self) -> &str {
        self
    }

    fn append(&mut self, text: &str) {
        self.push_str(text);
    }

    fn keep(&mut self, len: usize) {
        self.truncate(len);
    }
}

impl Editable for SecretString {
    fn text(&self) -> &str {
        self.as_str()
    }

    fn append(&mut self, text: &str) {
        self.push_str(text);
    }

    fn keep(&mut self, len: usize) {
        self.truncate(len);
    }
}

/// What a key did to the text.
#[derive(Debug, PartialEq, Eq)]
pub enum Edit {
    Changed,
    Send,
    Cancel,
    Ignored,
}

/// Enter sends and Shift+Enter starts a new line; Backspace removes a character, or a word with
/// Ctrl; Ctrl+U clears; Escape cancels.
pub fn edit(text: &mut impl Editable, key: &Key) -> Edit {
    match key.name.as_str() {
        "escape" => Edit::Cancel,
        "enter" if key.shift => {
            text.append("\n");
            Edit::Changed
        }
        "enter" => Edit::Send,
        "backspace" if key.control => {
            let kept = text.text().trim_end();
            let start = kept.rfind(char::is_whitespace).map_or(0, |at| at + 1);
            text.keep(start);
            Edit::Changed
        }
        "backspace" => {
            let last = text.text().char_indices().next_back();
            text.keep(last.map_or(0, |(at, _)| at));
            Edit::Changed
        }
        "u" if key.control => {
            text.keep(0);
            Edit::Changed
        }
        _ => match list::typed(key) {
            Some(typed) => {
                text.append(typed);
                Edit::Changed
            }
            None => Edit::Ignored,
        },
    }
}

#[cfg(test)]
#[path = "input_test.rs"]
mod tests;
