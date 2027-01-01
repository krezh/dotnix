use serde::Deserialize;
use std::collections::HashSet;

use crate::limits::filled;

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub(in crate::features::ai) struct CodexSettings {
    #[serde(deserialize_with = "filled")]
    pub(in crate::features::ai) command: String,
    pub(in crate::features::ai) disabled_limits: HashSet<String>,
}

impl Default for CodexSettings {
    fn default() -> Self {
        Self {
            command: super::INFO.command.to_owned(),
            disabled_limits: HashSet::new(),
        }
    }
}
