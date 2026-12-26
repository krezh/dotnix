use crate::features::ai::chat::conversation::{Backend, Model};

pub(in crate::features::ai) const MODELS: &[Model] = &[
    Model {
        name: "Haiku",
        alias: "haiku",
        backend: Backend::Claude,
        slug: "haiku",
        efforts: 5,
    },
    Model {
        name: "Sonnet",
        alias: "sonnet",
        backend: Backend::Claude,
        slug: "sonnet",
        efforts: 5,
    },
    Model {
        name: "Opus",
        alias: "opus",
        backend: Backend::Claude,
        slug: "opus",
        efforts: 5,
    },
];
