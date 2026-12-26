use super::super::info::Info;
use crate::{icons, theme::GREEN};
use std::sync::LazyLock;

pub(in crate::features::ai) const INFO: Info = Info {
    command: "codex",
    models: &[],
    name: "Codex",
    brand: "Codex",
    aliases: &["openai", "codex", "chatgpt"],
    glyph: ("ai-openai", &["openai-symbolic", "openai", "chatgpt"]),
    logo: &LOGO,
    color: GREEN,
    settings: |settings| (&settings.codex.command, &settings.codex.disabled_limits),
    fetch: |program, _| super::usage::fetch(program).map_err(Into::into),
};

static LOGO: LazyLock<std::path::PathBuf> =
    LazyLock::new(|| icons::bundle("ai-account-openai", include_str!("logo.svg")));
