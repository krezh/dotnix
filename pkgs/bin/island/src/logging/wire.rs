use std::{
    collections::BTreeMap,
    io::{BufRead, BufReader, Write},
    os::unix::net::UnixStream,
    path::PathBuf,
};

use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::cli::{self, Line, Mistake};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Ask {
    Watch(Watch),
    Levels,
    Set(String),
    Reset,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Watch {
    pub raise: BTreeMap<String, String>,
    pub backlog: bool,
    pub follow: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Greeting {
    pub backlog: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Home {
    #[default]
    Config,
    Environment,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Levels {
    pub now: String,
    pub usual: String,
    pub home: Home,
}

pub fn socket_path() -> Option<PathBuf> {
    crate::paths::runtime().map(|runtime| runtime.join("logs.sock"))
}

pub fn say<T: Serialize>(stream: &mut UnixStream, what: &T) -> bool {
    serde_json::to_string(what).is_ok_and(|line| writeln!(stream, "{line}").is_ok())
}

pub fn plain(text: impl Into<String>) -> Mistake {
    Mistake::new(Line::new().plain(text))
}

pub fn ask<T: DeserializeOwned>(ask: &Ask) -> Result<(T, BufReader<UnixStream>), Mistake> {
    let path = socket_path().ok_or_else(|| plain("XDG_RUNTIME_DIR is not set"))?;
    let mut stream = UnixStream::connect(path).map_err(|_| cli::not_running())?;
    if !say(&mut stream, ask) {
        return Err(cli::not_running());
    }
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader
        .read_line(&mut line)
        .map_err(|_| cli::not_running())?;
    let answer = serde_json::from_str(&line).map_err(|_| {
        plain("Cannot understand the running island, which may be an older one: restart it")
    })?;
    Ok((answer, reader))
}
