//! The sessions there are to log into, as their `.desktop` files describe them, and the one used
//! last.

use std::{fs, io, path::Path};

/// One session to log into.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    /// As the picker shows it.
    pub name: String,
    /// What starts it, word by word.
    pub exec: Vec<String>,
    /// Its file's name without `.desktop`, as `XDG_SESSION_DESKTOP` gives it.
    pub desktop: String,
    /// Its `DesktopNames`, as `XDG_CURRENT_DESKTOP` gives them.
    pub names: String,
}

impl Session {
    /// What the session is started with besides what PAM gives it.
    pub fn env(&self) -> Vec<String> {
        let mut env = vec![
            "XDG_SESSION_TYPE=wayland".to_owned(),
            format!("XDG_SESSION_DESKTOP={}", self.desktop),
        ];
        if !self.names.is_empty() {
            env.push(format!("XDG_CURRENT_DESKTOP={}", self.names));
        }
        env
    }
}

/// The session `text` describes, from a file named `desktop`; none where it is hidden or starts
/// nothing.
pub fn parse(desktop: &str, text: &str) -> Option<Session> {
    let mut entry = false;
    let (mut name, mut exec, mut names) = (None, None, String::new());
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            entry = line == "[Desktop Entry]";
            continue;
        }
        let Some((key, value)) = line.split_once('=').filter(|_| entry) else {
            continue;
        };
        match key.trim() {
            "Name" => name = Some(value.trim().to_owned()),
            "Exec" => exec = Some(value.trim().to_owned()),
            "DesktopNames" => names = value.trim().trim_end_matches(';').replace(';', ":"),
            "Hidden" | "NoDisplay" if value.trim() == "true" => return None,
            _ => {}
        }
    }
    let exec = words(&unescape(&exec?))?;
    if exec.is_empty() {
        return None;
    }
    Some(Session {
        name: name.unwrap_or_else(|| desktop.to_owned()),
        exec,
        desktop: desktop.to_owned(),
        names,
    })
}

/// `value` with the escapes any string in a `.desktop` file may hold undone, leaving the rest for
/// `words`.
fn unescape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('s') => out.push(' '),
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('\\') => out.push('\\'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

/// The words of an `Exec` line, quoted and escaped as the desktop entry spec has it, with field
/// codes left out; none where a quote is left open.
fn words(exec: &str) -> Option<Vec<String>> {
    let mut words = Vec::new();
    let mut word = String::new();
    let (mut started, mut coded, mut quoted) = (false, false, false);
    let mut end = |word: &mut String, started: &mut bool, coded: &mut bool| {
        if *started && !(word.is_empty() && *coded) {
            words.push(std::mem::take(word));
        }
        word.clear();
        (*started, *coded) = (false, false);
    };
    let mut chars = exec.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => quoted = !quoted,
            '\\' => match chars.peek() {
                Some(&next @ ('"' | '`' | '$' | '\\')) => {
                    chars.next();
                    word.push(next);
                }
                _ => word.push('\\'),
            },
            '%' => match chars.next() {
                Some('%') | None => word.push('%'),
                Some(_) => coded = true,
            },
            c if c.is_whitespace() && !quoted => {
                end(&mut word, &mut started, &mut coded);
                continue;
            }
            c => word.push(c),
        }
        started = true;
    }
    if quoted {
        return None;
    }
    end(&mut word, &mut started, &mut coded);
    Some(words)
}

/// Every session in `dir`, by name.
pub fn read(dir: &Path) -> Vec<Session> {
    let mut sessions: Vec<Session> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|file| {
            let path = file.path();
            let desktop = path
                .file_name()?
                .to_str()?
                .strip_suffix(".desktop")?
                .to_owned();
            parse(&desktop, &fs::read_to_string(&path).ok()?)
        })
        .collect();
    sessions.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    sessions
}

/// Where the session used last is noted down.
fn noted(state: &Path) -> std::path::PathBuf {
    state.join("last-session")
}

/// Which of `sessions` was used last, or else the first.
pub fn last(sessions: &[Session], state: &Path) -> usize {
    let last = fs::read_to_string(noted(state)).unwrap_or_default();
    sessions
        .iter()
        .position(|session| session.desktop == last.trim())
        .unwrap_or_default()
}

/// Notes `session` down as the one used last.
pub fn remember(session: &Session, state: &Path) -> io::Result<()> {
    let path = noted(state);
    let fresh = path.with_extension("new");
    fs::write(&fresh, &session.desktop)?;
    fs::rename(fresh, path)
}

#[cfg(test)]
#[path = "sessions_test.rs"]
mod tests;
