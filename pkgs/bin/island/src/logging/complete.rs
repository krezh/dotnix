use super::{level::RESET, names};

pub const EVERY_LEVEL: &[&str] = &["error", "warn", "info", "debug", "trace", "off"];
pub const LEVEL: &str = "level";

fn about(level: &str) -> &'static str {
    match level {
        "error" => "Errors only",
        "warn" => "Warnings and errors",
        "info" => "What island usually logs",
        "debug" => "More detail",
        "trace" => "Everything",
        _ => "Nothing",
    }
}

pub fn modules() -> Vec<&'static str> {
    names::all()
}

fn spec(current: &str, levels: &[&str]) -> Vec<(String, String)> {
    let start = current.rfind(',').map_or(0, |comma| comma + 1);
    let (before, part) = current.split_at(start);
    let levels_of = |name: &str| -> Vec<(String, String)> {
        levels
            .iter()
            .map(|level| (format!("{before}{name}={level}"), about(level).to_owned()))
            .collect()
    };
    if let Some((name, _)) = part.split_once('=') {
        return levels_of(name);
    }
    let names = names::all();
    let features = crate::features::NAMES;
    let mut words: Vec<(String, String)> = levels
        .iter()
        .map(|level| (format!("{before}{level}"), about(level).to_owned()))
        .collect();
    words.extend(names.iter().map(|name| {
        let about = if features.contains(name) {
            "Feature"
        } else {
            "Part of island"
        };
        (format!("{before}{name}"), about.to_owned())
    }));
    if names.contains(&part) {
        words.extend(levels_of(part));
    }
    words
}

pub fn complete(before: &[String], current: &str) -> Vec<(String, String)> {
    let word = |word: &str, about: &str| (word.to_owned(), about.to_owned());
    match before {
        [first, rest @ ..] if first == LEVEL => {
            if current.starts_with('-') || rest.first().is_some_and(|word| word == RESET) {
                return Vec::new();
            }
            let mut words = Vec::new();
            if rest.is_empty() {
                words.push(word(RESET, "Back to the usual level"));
            }
            words.extend(spec(current, EVERY_LEVEL));
            words
        }
        _ => {
            let mut words = Vec::new();
            if before.is_empty() {
                words.push(word(LEVEL, "Show or change what is logged"));
            }
            words.extend(spec(current, crate::cli::LEVELS));
            words
        }
    }
}
