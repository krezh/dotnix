use serde::Deserialize;
use std::collections::HashSet;

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub(in crate::features::ai) struct ClaudeSettings {
    pub(in crate::features::ai) command: String,
    pub(in crate::features::ai) disabled_limits: HashSet<String>,
    pub(in crate::features::ai) permissions: ClaudePermissions,
}

impl Default for ClaudeSettings {
    fn default() -> Self {
        Self {
            command: super::INFO.command.to_owned(),
            disabled_limits: HashSet::new(),
            permissions: ClaudePermissions::default(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub(in crate::features::ai) struct ClaudePermissions {
    pub(in crate::features::ai) tools: Vec<String>,
    pub(in crate::features::ai) allow: Vec<String>,
    pub(in crate::features::ai) deny: Vec<String>,
}

impl Default for ClaudePermissions {
    fn default() -> Self {
        Self {
            tools: vec![
                "WebSearch".to_owned(),
                "WebFetch".to_owned(),
                "AskUserQuestion".to_owned(),
            ],
            allow: vec!["WebSearch".to_owned(), "WebFetch".to_owned()],
            deny: Vec::new(),
        }
    }
}

impl ClaudePermissions {
    pub(in crate::features::ai) fn check(&self) -> Result<(), String> {
        for (name, entries) in [
            ("tools", &self.tools),
            ("allow", &self.allow),
            ("deny", &self.deny),
        ] {
            if entries.iter().any(|entry| entry.trim().is_empty()) {
                return Err(format!(
                    "claude.permissions.{name} entries must not be empty"
                ));
            }
        }
        Ok(())
    }
}
