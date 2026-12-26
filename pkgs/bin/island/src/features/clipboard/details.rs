use super::{class::Class, filter::Filter};
use crate::{
    features::GlyphSpec,
    theme::{GREEN, LAVENDER, PEACH, PINK, SAPPHIRE, YELLOW},
};

pub(super) struct Details {
    pub label: &'static str,
    pub tab: &'static str,
    pub glyph: GlyphSpec,
    pub color: u32,
    pub empty: (&'static str, &'static str),
}

impl Class {
    pub(super) const fn details(self) -> Details {
        match self {
            Self::Text => Details {
                label: "Text",
                tab: "Text",
                color: LAVENDER,
                glyph: ("clipboard-text", &["file-text"]),
                empty: ("No text yet", "Text you copy shows here."),
            },
            Self::Link => Details {
                label: "Link",
                tab: "Links",
                color: SAPPHIRE,
                glyph: ("clipboard-link", &["link"]),
                empty: ("No links yet", "Links you copy show here."),
            },
            Self::Code => Details {
                label: "Code",
                tab: "Code",
                color: GREEN,
                glyph: ("clipboard-code", &["code"]),
                empty: ("No code yet", "Code you copy shows here."),
            },
            Self::Color => Details {
                label: "Color",
                tab: "Colors",
                color: PINK,
                glyph: ("clipboard-color", &["palette"]),
                empty: ("No colors yet", "Colors you copy show here."),
            },
            Self::Picture => Details {
                label: "Picture",
                tab: "Images",
                color: PEACH,
                glyph: ("clipboard-image", &["image"]),
                empty: ("No images yet", "Images you copy show here."),
            },
            Self::Files => Details {
                label: "Files",
                tab: "Files",
                color: YELLOW,
                glyph: ("clipboard-files", &["folder"]),
                empty: ("No files yet", "Files you copy show here."),
            },
        }
    }
}

// Keep the tab order and the glyphs registered for those tabs together.
macro_rules! classes {
    ($($class:ident),+ $(,)?) => {
        pub(super) const FILTERS: &[Filter] = &[
            Filter::All,
            Filter::Pinned,
            $(Filter::Content(Class::$class),)+
        ];

        pub(super) const GLYPHS: &[GlyphSpec] = &[
            ("clipboard", &["clipboard"]),
            $(Class::$class.details().glyph,)+
            ("clipboard-search", &["search"]),
            ("clipboard-site", &["globe"]),
            ("clipboard-paste", &["clipboard-paste"]),
            ("clipboard-copy", &["copy"]),
            ("clipboard-pin", &["pin"]),
            ("clipboard-forget", &["trash-2"]),
        ];
    };
}

classes!(Text, Link, Code, Color, Picture, Files);
