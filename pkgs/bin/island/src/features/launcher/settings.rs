use serde::Deserialize;

use crate::limits::program;

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Settings {
    #[serde(deserialize_with = "program")]
    pub(super) terminal: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            terminal: vec!["xdg-terminal-exec".to_owned()],
        }
    }
}
