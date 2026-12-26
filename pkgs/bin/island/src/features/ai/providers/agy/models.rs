use crate::features::ai::chat::conversation::{Backend, Model};

pub(in crate::features::ai) const MODELS: &[Model] = &[
    Model {
        name: "Hydrogen",
        alias: "hydrogen",
        backend: Backend::Agy,
        slug: "gemini-4-hydrogen",
        efforts: 4,
    },
    Model {
        name: "Helium",
        alias: "helium",
        backend: Backend::Agy,
        slug: "gemini-helium",
        efforts: 4,
    },
    Model {
        name: "Carbon",
        alias: "carbon",
        backend: Backend::Agy,
        slug: "gemini-4-carbon",
        efforts: 3,
    },
    Model {
        name: "Neon",
        alias: "neon",
        backend: Backend::Agy,
        slug: "gemini-4-neon",
        efforts: 4,
    },
    Model {
        name: "Sonnet 5.5",
        alias: "agy-sonnet",
        backend: Backend::Agy,
        slug: "claude-sonnet-5-5",
        efforts: 3,
    },
    Model {
        name: "Opus 5.5",
        alias: "agy-opus",
        backend: Backend::Agy,
        slug: "claude-opus-5-5",
        efforts: 3,
    },
];
