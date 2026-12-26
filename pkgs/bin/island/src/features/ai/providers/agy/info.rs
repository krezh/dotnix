use super::super::info::Info;
use crate::{icons, theme::BLUE};
use std::sync::LazyLock;

pub(in crate::features::ai) const INFO: Info = Info {
    command: "agy",
    models: super::models::MODELS,
    name: "agy",
    brand: "Antigravity",
    aliases: &["antigravity"],
    glyph: ("ai-antigravity", &["antigravity-symbolic", "antigravity"]),
    logo: &LOGO,
    color: BLUE,
    settings: |settings| (&settings.agy.command, &settings.agy.disabled_limits),
    fetch: |program, _| super::usage::fetch(program).map_err(Into::into),
};

static LOGO: LazyLock<std::path::PathBuf> =
    LazyLock::new(|| icons::bundle("ai-account-antigravity", include_str!("logo.svg")));
