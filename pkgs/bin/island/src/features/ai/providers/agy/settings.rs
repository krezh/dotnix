use serde::Deserialize;
use std::collections::HashSet;

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub(in crate::features::ai) struct AgySettings {
    pub(in crate::features::ai) command: String,
    pub(in crate::features::ai) disabled_limits: HashSet<String>,
    pub(in crate::features::ai) permissions: AgyPermissions,
}

impl Default for AgySettings {
    fn default() -> Self {
        Self {
            command: super::INFO.command.to_owned(),
            disabled_limits: HashSet::new(),
            permissions: AgyPermissions::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub(in crate::features::ai) enum AgyPermissionMode {
    #[default]
    RequestReview,
    ProceedInSandbox,
    AlwaysProceed,
    Strict,
}

impl AgyPermissionMode {
    pub(in crate::features::ai) fn as_str(self) -> &'static str {
        match self {
            Self::RequestReview => "request-review",
            Self::ProceedInSandbox => "proceed-in-sandbox",
            Self::AlwaysProceed => "always-proceed",
            Self::Strict => "strict",
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub(in crate::features::ai) struct AgyPermissions {
    pub(in crate::features::ai) mode: AgyPermissionMode,
    pub(in crate::features::ai) allow: Vec<String>,
    pub(in crate::features::ai) ask: Vec<String>,
    pub(in crate::features::ai) deny: Vec<String>,
}

impl Default for AgyPermissions {
    fn default() -> Self {
        Self {
            mode: AgyPermissionMode::RequestReview,
            allow: vec!["read_url(*)".to_owned()],
            ask: Vec::new(),
            deny: vec![
                "command(*)".to_owned(),
                "write_file(*)".to_owned(),
                "read_file(*)".to_owned(),
                "mcp(*)".to_owned(),
                "execute_url(*)".to_owned(),
                "download_url(*)".to_owned(),
            ],
        }
    }
}

impl AgyPermissions {
    pub(in crate::features::ai) fn check(&self) -> Result<(), String> {
        for (name, entries) in [
            ("allow", &self.allow),
            ("ask", &self.ask),
            ("deny", &self.deny),
        ] {
            if entries.iter().any(|entry| entry.trim().is_empty()) {
                return Err(format!("agy.permissions.{name} entries must not be empty"));
            }
        }
        Ok(())
    }
}
