use std::path::PathBuf;

use crate::{
    apps,
    features::Suggestion,
    theme::{GREEN, MAUVE, TEAL},
    wm::Window,
};

/// How many suggestions show at most.
const MOST: usize = 2;

/// What sort of app is focused, for which suggestions and starters fit it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Terminal,
    Browser,
    Editor,
    Other,
}

const TERMINALS: [&str; 12] = [
    "kitty",
    "foot",
    "alacritty",
    "wezterm",
    "ghostty",
    "monstar",
    "konsole",
    "xterm",
    "terminal",
    "rio",
    "st-256color",
    "termite",
];
const BROWSERS: [&str; 9] = [
    "firefox",
    "zen",
    "chromium",
    "chrome",
    "brave",
    "librewolf",
    "vivaldi",
    "floorp",
    "qutebrowser",
];
const EDITORS: [&str; 9] = [
    "zed",
    "code",
    "codium",
    "neovide",
    "emacs",
    "jetbrains",
    "kate",
    "gedit",
    "helix",
];

pub fn kind(class: &str) -> Kind {
    let class = class.to_lowercase();
    let any = |names: &[&str]| names.iter().any(|name| class.contains(name));
    if any(&TERMINALS) {
        Kind::Terminal
    } else if any(&BROWSERS) {
        Kind::Browser
    } else if any(&EDITORS) {
        Kind::Editor
    } else {
        Kind::Other
    }
}

/// How an offer is marked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Look {
    /// One of the chat's own glyphs, by its key, in the color.
    Glyph(&'static str, u32),
    /// The app's own icon.
    Icon(PathBuf),
    /// The app's first letter, for one without an icon.
    Letter(String),
}

/// Something going on, offered as a question to ask.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub look: Look,
    /// Where it comes from, said first and fainter.
    pub from: String,
    /// What it is, for Claude to word a question from; also what knows the wording again.
    pub about: String,
    /// Asked as it is when no better wording comes.
    pub question: String,
    /// Only the start of a question, for you to finish, such as about a game island knows nothing
    /// of beyond its name.
    pub open: bool,
}

/// A terminal's title when it names a command running, rather than a folder or the shell.
fn command(title: &str) -> Option<&str> {
    let title = title.trim();
    let shell = matches!(title, "fish" | "zsh" | "bash" | "sh" | "nu" | "nushell");
    let place = title.starts_with(['~', '/']) || (title.contains('@') && title.contains(':'));
    (!title.is_empty() && !shell && !place && title.contains(' ')).then_some(title)
}

/// A title without the app's own name at its end, such as a browser's after the page.
fn without_app<'a>(title: &'a str, app: &str) -> &'a str {
    let title = title.trim();
    let app = app.to_lowercase();
    for separator in [" — ", " – ", " - ", " · "] {
        if let Some((before, after)) = title.rsplit_once(separator) {
            let after = after.to_lowercase();
            if !before.trim().is_empty()
                && (after.contains(&app) || app.split(' ').any(|word| after.contains(word)))
            {
                return before.trim();
            }
        }
    }
    title
}

/// A window's file, from an editor's title such as `converse.rs — island`.
fn file(title: &str) -> &str {
    title
        .split([' ', '—', '–'])
        .find(|part| part.contains('.') && !part.ends_with('.'))
        .unwrap_or_else(|| title.split(" — ").next().unwrap_or(title))
        .trim()
}

/// What the focused window offers, from its app and title.
pub fn focused(window: &Window) -> Option<Offer> {
    let class = window.class.trim();
    if class.is_empty() {
        return None;
    }
    let app = apps::app(class);
    let name = apps::name(&app, class);
    let title = window.title.trim();
    let from = |detail: &str| {
        if detail.is_empty() || detail.eq_ignore_ascii_case(&name) {
            format!("{name} · {class}")
        } else {
            format!("{name} · {detail}")
        }
    };
    match kind(class) {
        Kind::Terminal => {
            let command = command(title)?;
            Some(Offer {
                look: Look::Glyph("ai-command", GREEN),
                from: from(command),
                about: format!("a terminal running the command `{command}`"),
                question: format!("Explain what this does: {command}"),
                open: false,
            })
        }
        Kind::Browser => {
            let page = without_app(title, &name);
            if page.is_empty() || page.eq_ignore_ascii_case(&name) || page == "New Tab" {
                return None;
            }
            Some(Offer {
                look: Look::Glyph("ai-web", TEAL),
                from: from(page),
                about: format!("a web page titled “{page}”, open in {name}"),
                question: format!("Tell me about “{page}”"),
                open: false,
            })
        }
        Kind::Editor => {
            let file = file(without_app(title, &name));
            if file.is_empty() {
                return None;
            }
            Some(Offer {
                look: Look::Glyph("ai-code", MAUVE),
                from: from(title),
                about: format!("the file {file}, open in {name}"),
                question: format!("In {file}, "),
                open: true,
            })
        }
        Kind::Other => {
            let shown = if app.name.is_none() && !title.is_empty() {
                title.to_owned()
            } else {
                name.clone()
            };
            Some(Offer {
                look: app
                    .icon
                    .map_or_else(|| Look::Letter(shown.clone()), Look::Icon),
                from: if shown == class {
                    shown.clone()
                } else {
                    format!("{shown} · {class}")
                },
                about: format!("the app or game {shown}"),
                question: format!("In {shown}, "),
                open: true,
            })
        }
    }
}

fn offer(suggestion: Suggestion) -> Offer {
    Offer {
        look: Look::Glyph(suggestion.glyph, suggestion.tint),
        from: suggestion.from,
        about: suggestion.about,
        question: suggestion.question,
        open: false,
    }
}

fn ignored(ignore: &[String], names: &[&str]) -> bool {
    ignore.iter().any(|ignored| {
        let ignored = ignored.trim();
        !ignored.is_empty()
            && names
                .iter()
                .any(|name| name.trim().eq_ignore_ascii_case(ignored))
    })
}

/// What is going on, as at most two offers: the focused window first, then what other features
/// lend, leaving out the apps in `ignore`.
pub fn offers(
    window: Option<&Window>,
    suggestions: Vec<Suggestion>,
    ignore: &[String],
) -> Vec<Offer> {
    let focused = window
        .filter(|window| {
            let name = apps::name(&apps::app(&window.class), &window.class);
            !ignored(ignore, &[&window.class, &name])
        })
        .and_then(focused);
    focused
        .into_iter()
        .chain(
            suggestions
                .into_iter()
                .filter(|suggestion| !ignored(ignore, &[&suggestion.app]))
                .map(offer),
        )
        .take(MOST)
        .collect()
}

#[cfg(test)]
#[path = "context_test.rs"]
mod tests;
