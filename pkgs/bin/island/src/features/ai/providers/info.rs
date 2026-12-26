use super::{Failure, agy, claude, codex};
use crate::features::{
    GlyphSpec,
    ai::{
        chat::conversation::Model,
        settings::Settings,
        state::{Provider, Source, SourceReport},
    },
};
use std::{collections::HashSet, path::PathBuf, sync::LazyLock};

type Publish<'a> = &'a mut dyn FnMut(Option<String>, Option<Provider>);
type Fetch = fn(&str, Publish<'_>) -> Result<SourceReport, Failure>;

pub(in crate::features::ai) struct Info {
    pub command: &'static str,
    pub models: &'static [Model],
    pub name: &'static str,
    pub brand: &'static str,
    pub aliases: &'static [&'static str],
    pub glyph: GlyphSpec,
    pub logo: &'static LazyLock<PathBuf>,
    pub color: u32,
    pub settings: fn(&Settings) -> (&str, &HashSet<String>),
    pub fetch: Fetch,
}

impl Source {
    pub(in crate::features::ai) const ALL: [Self; 3] = [Self::Claude, Self::Agy, Self::Codex];

    pub(in crate::features::ai) fn info(self) -> &'static Info {
        match self {
            Self::Claude => &claude::INFO,
            Self::Agy => &agy::INFO,
            Self::Codex => &codex::INFO,
        }
    }

    pub(in crate::features::ai) fn name(self) -> &'static str {
        self.info().name
    }
}

impl Provider {
    pub(in crate::features::ai) fn brand(&self) -> &'static Info {
        // A provider can report another brand's account. Keep Claude and OpenAI precedence.
        for source in [Source::Claude, Source::Codex] {
            let info = source.info();
            if self.source == source
                || info.aliases.iter().any(|alias| {
                    self.name
                        .as_bytes()
                        .windows(alias.len())
                        .any(|part| part.eq_ignore_ascii_case(alias.as_bytes()))
                })
            {
                return info;
            }
        }
        self.source.info()
    }
}
