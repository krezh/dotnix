use super::super::info::Info;
use crate::{icons, theme::PEACH};
use std::sync::LazyLock;

pub(in crate::features::ai) const INFO: Info = Info {
    command: "claude",
    models: super::models::MODELS,
    name: "Claude Code",
    brand: "Claude",
    aliases: &["claude", "anthropic"],
    glyph: ("ai-claude", &["claude-symbolic", "claude"]),
    logo: &LOGO,
    color: PEACH,
    settings: |settings| (&settings.claude.command, &settings.claude.disabled_limits),
    fetch: |_, publish| super::usage::fetch(publish),
};

static LOGO: LazyLock<std::path::PathBuf> =
    LazyLock::new(|| icons::bundle("ai-harness-claude", include_str!("logo.svg")));
