use std::fmt;

use chrono::{DateTime, Local, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use tracing::{
    Event, Level,
    field::{Field, Visit},
};

const FROM_LOG: &str = "log";
const UNTAGGED: &str = "output";
const PROCESS_EXITED: &str = "98e322203f7a4ed290d09fe03c09fe15";

use super::filter::CRATE;

pub fn module(target: &str) -> &str {
    target
        .strip_prefix("island::features::")
        .or_else(|| target.strip_prefix("island::"))
        .unwrap_or(target)
}

pub fn within(module: &str, name: &str) -> bool {
    module
        .strip_prefix(name)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with("::"))
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub time: i64,
    pub level: String,
    pub module: String,
    pub message: String,
    pub fields: Vec<(String, String)>,
    pub pid: u32,
    #[serde(skip)]
    pub run: Option<(String, String)>,
}

impl Entry {
    pub fn level(&self) -> Level {
        self.level.parse().unwrap_or(Level::INFO)
    }

    pub fn at(&self) -> DateTime<Local> {
        DateTime::<Utc>::from_timestamp_micros(self.time)
            .unwrap_or_default()
            .with_timezone(&Local)
    }

    pub fn is_start(&self) -> bool {
        self.module == "island" && self.message == "starting"
    }

    pub fn field(&self, name: &str) -> Option<&str> {
        self.fields
            .iter()
            .find(|(field, _)| field == name)
            .map(|(_, value)| value.as_str())
    }

    pub fn repeats(&self, other: &Self) -> bool {
        self.level == other.level
            && self.module == other.module
            && self.message == other.message
            && self.fields == other.fields
    }

    fn ending(time: i64, code: &str, said: &str) -> Self {
        let status = said.rsplit_once("status=").map_or("", |(_, status)| status);
        let (number, name) = status.split_once('/').unwrap_or((status, status));
        let (message, field, value) = match code {
            "exited" => ("island stopped with an error", "exit", number),
            "killed" if matches!(name, "KILL" | "TERM") => ("island was killed", "signal", name),
            _ => ("island crashed", "signal", name),
        };
        Self {
            time,
            level: Level::ERROR.as_str().to_owned(),
            module: CRATE.to_owned(),
            message: message.to_owned(),
            fields: vec![(field.to_owned(), value.to_owned())],
            pid: 0,
            run: None,
        }
    }

    pub fn from_journal(record: &Map<String, Value>) -> Option<Self> {
        let read = |name: &str| record.get(name).and_then(text);
        let time = read("_SOURCE_REALTIME_TIMESTAMP")
            .or_else(|| read("__REALTIME_TIMESTAMP"))?
            .parse()
            .ok()?;
        if read("SYSLOG_IDENTIFIER").as_deref() == Some("systemd") {
            return (read("MESSAGE_ID").as_deref() == Some(PROCESS_EXITED))
                .then(|| Some(Self::ending(time, &read("EXIT_CODE")?, &read("MESSAGE")?)))
                .flatten();
        }
        let target = read("TARGET");
        let from_log = target.as_deref() == Some(FROM_LOG);
        let level = match (read("PRIORITY").as_deref(), &target) {
            (Some("0" | "1" | "2" | "3"), _) => Level::ERROR,
            (Some("4"), _) => Level::WARN,
            (Some("6"), Some(_)) => Level::DEBUG,
            (Some("7"), _) => Level::TRACE,
            _ => Level::INFO,
        };
        let module = if from_log {
            read("F_LOG_TARGET").or(target)
        } else {
            target
        }
        .map_or_else(
            || UNTAGGED.to_owned(),
            |target| self::module(&target).to_owned(),
        );
        let mut fields: Vec<(String, String)> = record
            .iter()
            .filter(|(name, _)| !(from_log && name.starts_with("F_LOG_")))
            .filter_map(|(name, value)| {
                Some((name.strip_prefix("F_")?.to_lowercase(), text(value)?))
            })
            .collect();
        fields.sort();
        Some(Self {
            time,
            level: level.as_str().to_owned(),
            module,
            message: read("MESSAGE").unwrap_or_default(),
            fields,
            pid: read("_PID")
                .and_then(|pid| pid.parse().ok())
                .unwrap_or_default(),
            run: read("_BOOT_ID").zip(read("_EXE")),
        })
    }
}

fn text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Array(parts) if parts.iter().all(Value::is_number) => {
            let bytes: Vec<u8> = parts
                .iter()
                .filter_map(|part| part.as_u64()?.try_into().ok())
                .collect();
            Some(String::from_utf8_lossy(&bytes).into_owned())
        }
        Value::Array(parts) => parts.iter().find_map(text),
        _ => None,
    }
}

#[derive(Default)]
struct Collect {
    message: String,
    fields: Vec<(String, String)>,
}

impl Collect {
    fn record(&mut self, field: &Field, value: String) {
        if field.name() == "message" {
            self.message = value;
        } else {
            self.fields.push((field.name().to_owned(), value));
        }
    }
}

impl Visit for Collect {
    fn record_str(&mut self, field: &Field, value: &str) {
        self.record(field, value.to_owned());
    }

    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        self.record(field, format!("{value:?}"));
    }
}

pub fn entry(event: &Event<'_>) -> Entry {
    let metadata = event.metadata();
    let mut collect = Collect::default();
    event.record(&mut collect);
    let mut target = metadata.target().to_owned();
    if target == FROM_LOG {
        if let Some((_, real)) = collect.fields.iter().find(|(name, _)| name == "log.target") {
            target.clone_from(real);
        }
        collect.fields.retain(|(name, _)| !name.starts_with("log."));
    }
    Entry {
        time: Utc::now().timestamp_micros(),
        level: metadata.level().as_str().to_owned(),
        module: module(&target).to_owned(),
        message: collect.message,
        fields: collect.fields,
        pid: std::process::id(),
        run: None,
    }
}

#[cfg(test)]
#[path = "entry_test.rs"]
mod tests;
