use std::io::{self, Write};

use chrono::{Datelike, Local};
use serde_json::{Map, Value, json};

use crate::cli::{Line, Tone};

use super::entry::Entry;

pub const CLOCK: &str = "%H:%M:%S%.3f";
const DATED: &str = "%Y-%m-%d %H:%M:%S%.3f";
const MODULE: usize = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Terminal { colour: bool },
    Plain,
    Json,
}

fn printable(text: &str) -> String {
    let mut shown = String::with_capacity(text.len());
    for char in text.chars() {
        match char {
            '\n' => shown.push_str("\n    "),
            '\t' => shown.push('\t'),
            char if char.is_control() => shown.extend(char.escape_default()),
            char => shown.push(char),
        }
    }
    shown
}

pub fn line(entry: &Entry, clock: &str) -> Line {
    let tone = match entry.level.as_str() {
        "ERROR" => Tone::Bad,
        "WARN" => Tone::Warning,
        "INFO" => Tone::Good,
        "DEBUG" => Tone::Command,
        _ => Tone::Heading,
    };
    let line = Line::new()
        .push(Tone::Faint, entry.at().format(clock).to_string())
        .plain(" ")
        .push(tone, format!("{:>5}", entry.level))
        .plain(" ")
        .push(Tone::Muted, format!("{:<MODULE$}", entry.module))
        .plain(" ")
        .plain(printable(&entry.message));
    entry.fields.iter().fold(line, |line, (name, value)| {
        line.plain(" ")
            .push(Tone::Italic, name.clone())
            .push(Tone::Faint, "=")
            .plain(printable(value))
    })
}

fn json(entry: &Entry) -> Value {
    let fields: Map<String, Value> = entry
        .fields
        .iter()
        .map(|(name, value)| (name.clone(), Value::from(value.as_str())))
        .collect();
    json!({
        "time": entry.at().to_rfc3339(),
        "level": entry.level.to_lowercase(),
        "module": entry.module,
        "message": entry.message,
        "fields": fields,
        "pid": entry.pid,
    })
}

fn how_started(before: Option<&Entry>, now: &Entry) -> &'static str {
    let Some(before) = before else {
        return "island started";
    };
    match (&before.run, &now.run) {
        (Some((old, _)), Some((new, _))) if old != new => "island started",
        (Some((_, old)), Some((_, new))) if old != new => "island restarted with a new build",
        _ => "island restarted",
    }
}

pub struct Printer<W> {
    out: W,
    look: Look,
    live: bool,
    day: Option<chrono::NaiveDate>,
    started: Option<(Entry, &'static str)>,
    before: Option<Entry>,
    last: Option<Entry>,
    until: i64,
    again: usize,
}

impl<W: Write> Printer<W> {
    pub fn new(out: W, look: Look) -> Self {
        Self {
            out,
            look,
            live: false,
            day: None,
            started: None,
            before: None,
            last: None,
            until: 0,
            again: 0,
        }
    }

    pub fn go_live(&mut self) -> io::Result<()> {
        self.flush()?;
        self.live = true;
        self.out.flush()
    }

    pub fn holds(&self) -> bool {
        self.live && self.again > 0
    }

    pub fn show(&mut self, entry: Entry, wanted: bool) -> io::Result<()> {
        match self.look {
            Look::Json if wanted => return writeln!(self.out, "{}", json(&entry)),
            Look::Plain if wanted => {
                return writeln!(self.out, "{}", line(&entry, DATED).render(false));
            }
            Look::Json | Look::Plain => return Ok(()),
            Look::Terminal { .. } => {}
        }
        if entry.is_start() {
            self.flush()?;
            self.last = None;
            let how = how_started(self.before.as_ref(), &entry);
            self.before = Some(entry.clone());
            self.started = Some((entry.clone(), how));
            return if wanted { self.head(&entry) } else { Ok(()) };
        }
        if !wanted {
            return Ok(());
        }
        if let Some(last) = &self.last
            && last.repeats(&entry)
            && last.at().date_naive() == entry.at().date_naive()
        {
            self.again += 1;
            self.until = entry.time;
            return Ok(());
        }
        self.flush()?;
        if self.live {
            self.print(&entry, None)?;
        }
        self.last = Some(entry);
        Ok(())
    }

    pub fn flush(&mut self) -> io::Result<()> {
        let again = std::mem::take(&mut self.again);
        if self.live {
            if let Some(last) = &self.last
                && again > 0
            {
                let entry = Entry {
                    time: self.until,
                    ..last.clone()
                };
                self.print(&entry, Some(format!("×{again} more")))?;
            }
            return Ok(());
        }
        let Some(last) = self.last.take() else {
            return Ok(());
        };
        let note = (again > 0).then(|| {
            let until = Entry {
                time: self.until,
                ..last.clone()
            };
            format!("×{} until {}", again + 1, until.at().format("%H:%M:%S"))
        });
        self.print(&last, note)
    }

    fn write(&mut self, line: &Line) -> io::Result<()> {
        let colour = matches!(self.look, Look::Terminal { colour: true });
        writeln!(self.out, "{}", line.render(colour).trim_end())
    }

    fn head(&mut self, entry: &Entry) -> io::Result<()> {
        let day = entry.at().date_naive();
        if self.day != Some(day) {
            if self.day.is_some() {
                self.write(&Line::new())?;
            }
            let format = if day.year() == Local::now().year() {
                "%A %-d %B"
            } else {
                "%A %-d %B %Y"
            };
            self.write(&Line::new().push(Tone::Heading, day.format(format).to_string()))?;
            self.day = Some(day);
        }
        if let Some((started, how)) = self.started.take() {
            self.write(
                &Line::new()
                    .push(Tone::Faint, started.at().format(CLOCK).to_string())
                    .push(Tone::Track, " ── ")
                    .push(Tone::Muted, how)
                    .push(Tone::Track, " ──────────"),
            )?;
        }
        Ok(())
    }

    fn print(&mut self, entry: &Entry, note: Option<String>) -> io::Result<()> {
        self.head(entry)?;
        let line = line(entry, CLOCK);
        self.write(&match note {
            Some(note) => line.plain("  ").push(Tone::Value, note),
            None => line,
        })
    }
}

#[cfg(test)]
#[path = "show_test.rs"]
mod tests;
