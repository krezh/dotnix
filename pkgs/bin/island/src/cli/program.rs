//! What `island` takes outside `island ctl`, written down once: its options, `island logs`,
//! `island completions` and the features' own commands, such as `island ai-hook`.

/// What an option's value is.
#[derive(Clone, Copy, Debug)]
pub enum Kind {
    Number,
    Path,
    Text,
    /// One of these, and only these.
    OneOf(&'static [&'static str]),
    /// Free text, with these offered when completing.
    Suggested(fn() -> Vec<&'static str>),
}

#[derive(Debug)]
pub struct Opt {
    pub long: &'static str,
    pub short: Option<char>,
    /// The value's name in help, such as `px`, and what it is; `None` for a flag.
    pub value: Option<(&'static str, Kind)>,
    pub about: &'static str,
}

impl Opt {
    pub fn spelled(&self) -> String {
        format!("--{}", self.long)
    }

    pub fn is(&self, token: &str) -> bool {
        token.strip_prefix("--") == Some(self.long)
            || self.short.is_some_and(|short| {
                token
                    .strip_prefix('-')
                    .and_then(|rest| rest.parse::<char>().ok())
                    == Some(short)
            })
    }
}

const fn opt(long: &'static str, value: (&'static str, Kind), about: &'static str) -> Opt {
    Opt {
        long,
        short: None,
        value: Some(value),
        about,
    }
}

pub const ISLAND: &[Opt] = &[
    opt(
        "config",
        ("path", Kind::Path),
        "Config file, by default $XDG_CONFIG_HOME/island/config.toml",
    ),
    opt(
        "radius",
        ("px", Kind::Number),
        "Corner radius, over the config's",
    ),
    opt(
        "power",
        ("p", Kind::Number),
        "Corner curve, 2 circular and 4 squircle, over the config's",
    ),
    opt(
        "opacity",
        ("a", Kind::Number),
        "Body opacity from 0 to 1, over the config's",
    ),
    opt(
        "icon-theme",
        ("name", Kind::Text),
        "Icon theme, over the config's",
    ),
    Opt {
        long: "preview",
        short: None,
        value: None,
        about: "Run beside a running island with its own data, or as the island if none runs; first, it makes ctl and logs reach that one",
    },
];

pub const CHECK: &[Opt] = &[opt(
    "config",
    ("path", Kind::Path),
    "Config file, by default $XDG_CONFIG_HOME/island/config.toml",
)];

pub const LEVELS: &[&str] = &["error", "warn", "info", "debug", "trace"];

fn times() -> Vec<&'static str> {
    vec!["10m", "1h", "today", "yesterday"]
}

fn boots() -> Vec<&'static str> {
    vec!["0", "-1", "-2"]
}

pub const LOGS: &[Opt] = &[
    Opt {
        long: "lines",
        short: Some('n'),
        value: Some(("count", Kind::Number)),
        about: "Recent entries to show before following, 50 unless given",
    },
    opt(
        "since",
        ("when", Kind::Suggested(times)),
        "Show all since then, such as 1h, yesterday or 09:00",
    ),
    opt(
        "boot",
        ("which", Kind::Suggested(boots)),
        "Show all from one boot: 0 is this one, -1 the one before",
    ),
    Opt {
        long: "grep",
        short: Some('g'),
        value: Some(("text", Kind::Text)),
        about: "Only entries with this in their message or details",
    },
    Opt {
        long: "errors",
        short: Some('e'),
        value: None,
        about: "Only warnings and errors",
    },
    opt(
        "level",
        ("level", Kind::OneOf(LEVELS)),
        "The same as the level on its own",
    ),
    opt(
        "module",
        ("name", Kind::Suggested(crate::logging::modules)),
        "The same as the name on its own",
    ),
    Opt {
        long: "json",
        short: None,
        value: None,
        about: "Print each entry as a line of JSON",
    },
    Opt {
        long: "no-follow",
        short: None,
        value: None,
        about: "Print the recent entries and stop",
    },
];

pub const LOGS_WORDS: Words = Words {
    usage: "[what...] [options]",
    title: "What",
    rows: &[
        (
            "audio",
            "Only this feature or module; name several to see each",
        ),
        (
            "audio=debug",
            "And have island log that much of it while you watch",
        ),
        (
            "debug",
            "This level and more severe ones, logged while you watch",
        ),
        ("level", "Show what is being logged"),
        (
            "level <what>",
            "Log that until island restarts, such as audio=debug",
        ),
        ("level reset", "Go back to the config's level"),
    ],
    examples: &[
        "island logs audio=debug tray",
        "island logs --since 1h --errors",
        "island logs --boot -1 --grep suspend",
        "island logs level audio=debug",
    ],
    options: LOGS,
    complete: crate::logging::complete,
};

pub const SHELLS: &[&str] = &["bash", "fish", "zsh"];

/// A feature's own command, waiting for island's answer.
#[derive(Debug)]
pub struct Client {
    pub name: &'static str,
    pub about: &'static str,
    /// What it takes, named so in help, and the values it knows.
    pub value: &'static str,
    pub values: &'static [&'static str],
    /// A line under its help, such as what else it takes.
    pub note: Option<&'static str>,
    /// As [`Sub::for_programs`].
    pub for_programs: bool,
}

#[derive(Debug)]
pub struct Words {
    pub usage: &'static str,
    pub title: &'static str,
    pub rows: &'static [(&'static str, &'static str)],
    pub examples: &'static [&'static str],
    pub options: &'static [Opt],
    pub complete: fn(&[String], &str) -> Vec<(String, String)>,
}

#[derive(Debug)]
pub enum Takes {
    /// `island ctl`'s commands.
    Ctl,
    Options(&'static [Opt]),
    Words(&'static Words),
    /// One value, named so in help, from these.
    One(&'static str, &'static [&'static str]),
}

#[derive(Debug)]
pub struct Sub {
    pub name: &'static str,
    pub about: &'static str,
    pub takes: Takes,
    /// A line under its help, such as where it reads from.
    pub note: Option<&'static str>,
    /// Run by another program rather than typed, such as a feature's client: help lists it apart
    /// and nothing completes it.
    pub for_programs: bool,
}

/// Every command `island` takes, its own first, then the features'.
pub fn commands() -> Vec<Sub> {
    let own = [
        Sub {
            name: "ctl",
            about: "Control the running island",
            takes: Takes::Ctl,
            note: None,
            for_programs: false,
        },
        Sub {
            name: "logs",
            about: "Show and follow island's log, or change what is logged",
            takes: Takes::Words(&LOGS_WORDS),
            note: Some(
                "Earlier entries come from the journal, with the lock's, the screensaver's and the login screen's.",
            ),
            for_programs: false,
        },
        Sub {
            name: "lock",
            about: "Lock the screen",
            takes: Takes::Options(crate::lock::OPTIONS),
            note: Some(
                "With --preview before it, tries the lock out: any password but wrong unlocks.",
            ),
            for_programs: false,
        },
        Sub {
            name: "screensaver",
            about: "Play the screensaver until something is touched",
            takes: Takes::Options(crate::screensaver::OPTIONS),
            note: Some("It ends once the session is locked, and the lock goes on from it."),
            for_programs: false,
        },
        Sub {
            name: "greet",
            about: "Show the login screen, for greetd",
            takes: Takes::Options(crate::greet::OPTIONS),
            note: Some(
                "greetd starts it inside umbriel. With --preview before it, any password but wrong logs in.",
            ),
            for_programs: false,
        },
        Sub {
            name: "check",
            about: "Validate a config file and exit",
            takes: Takes::Options(CHECK),
            note: Some("Also accepts a path directly: island check /path/to/config.toml."),
            for_programs: false,
        },
        Sub {
            name: "completions",
            about: "Print shell completions for island",
            takes: Takes::One("shell", SHELLS),
            note: Some("Such as island completions fish | source"),
            for_programs: false,
        },
    ];
    own.into_iter()
        .chain(crate::features::clients().into_iter().map(|client| Sub {
            name: client.name,
            about: client.about,
            takes: Takes::One(client.value, client.values),
            note: client.note,
            for_programs: client.for_programs,
        }))
        .collect()
}

pub fn find(name: &str) -> Option<Sub> {
    commands().into_iter().find(|sub| sub.name == name)
}
