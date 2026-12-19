//! Logs in through greetd: asks it to log the user in, answers what it asks with the password, and
//! once that is right has it start the session picked, which it does once the greeter has gone.

#![forbid(unsafe_code)]

use std::{
    io::{self, Read, Write},
    ops::Deref,
    os::unix::net::UnixStream,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

use serde::{Deserialize, Serialize};
use tracing::{debug, info, warn};
use zeroize::Zeroize;

use super::sessions::{self, Session};
use crate::lock::{Authenticator, Password, Verdict};

/// Where greetd says its socket is, to the greeter it starts.
pub const SOCK: &str = "GREETD_SOCK";

/// What greetd is sent.
#[derive(Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Request<'a> {
    CreateSession {
        username: &'a str,
    },
    PostAuthMessageResponse {
        #[serde(skip_serializing_if = "Option::is_none")]
        response: Option<&'a str>,
    },
    StartSession {
        cmd: &'a [String],
        env: &'a [String],
    },
    CancelSession,
}

/// What greetd answers.
#[derive(Debug, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Reply {
    Success,
    Error {
        error_type: String,
        description: String,
    },
    AuthMessage {
        auth_message_type: String,
        auth_message: String,
    },
}

/// Counts what is written to it.
struct Count(usize);

impl Write for Count {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0 += bytes.len();
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// A request as greetd reads it, in one buffer that never grows and is wiped once dropped, as it
/// may hold the password.
pub struct Frame(Vec<u8>);

impl Deref for Frame {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        &self.0
    }
}

impl Drop for Frame {
    fn drop(&mut self) {
        self.0.as_mut_slice().zeroize();
    }
}

/// `request` as greetd reads it: its length in this machine's byte order, then the JSON.
pub fn framed(request: &Request<'_>) -> io::Result<Frame> {
    let mut count = Count(0);
    serde_json::to_writer(&mut count, request).map_err(io::Error::other)?;
    let length = u32::try_from(count.0).map_err(io::Error::other)?;
    let mut frame = Frame(Vec::with_capacity(4 + count.0));
    frame.0.extend_from_slice(&length.to_ne_bytes());
    serde_json::to_writer(&mut frame.0, request).map_err(io::Error::other)?;
    Ok(frame)
}

fn send(stream: &mut UnixStream, request: &Request<'_>) -> io::Result<()> {
    stream.write_all(&framed(request)?)
}

/// `word` as `/bin/sh` reads it back, since greetd joins a session's command with spaces and runs
/// it through the shell.
pub fn quoted(word: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "_@%+=:,./-".contains(c);
    if !word.is_empty() && word.chars().all(plain) {
        return word.to_owned();
    }
    format!("'{}'", word.replace('\'', r"'\''"))
}

/// The longest reply read; greetd's own are far shorter.
const LONGEST: usize = 1 << 16;

fn receive(stream: &mut UnixStream) -> io::Result<Reply> {
    let mut length = [0; 4];
    stream.read_exact(&mut length)?;
    let length = u32::from_ne_bytes(length) as usize;
    if length > LONGEST {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("greetd's reply says it is {length} bytes long"),
        ));
    }
    let mut body = vec![0; length];
    stream.read_exact(&mut body)?;
    serde_json::from_slice(&body).map_err(io::Error::other)
}

pub struct Greetd {
    user: String,
    sessions: Vec<Session>,
    /// Which of them the picker shows.
    chosen: Arc<AtomicUsize>,
    /// Where the one used last is noted down.
    state: PathBuf,
    stream: Option<UnixStream>,
    /// Told once a session is to start.
    started: Box<dyn FnMut() + Send>,
}

impl Greetd {
    pub fn new(
        user: String,
        sessions: Vec<Session>,
        (chosen, state): (Arc<AtomicUsize>, PathBuf),
        started: Box<dyn FnMut() + Send>,
    ) -> Self {
        Self {
            user,
            sessions,
            chosen,
            state,
            stream: None,
            started,
        }
    }

    fn stream(&mut self) -> io::Result<&mut UnixStream> {
        if self.stream.is_none() {
            let path = std::env::var_os(SOCK)
                .ok_or_else(|| io::Error::other(format!("{SOCK} is not set")))?;
            self.stream = Some(UnixStream::connect(path)?);
        }
        Ok(self.stream.as_mut().expect("connected above"))
    }

    fn ask(&mut self, request: &Request<'_>) -> io::Result<Reply> {
        let stream = self.stream()?;
        send(stream, request)?;
        receive(stream)
    }

    /// Lets go of a login half done, so the next try starts afresh.
    fn cancel(&mut self) {
        if let Err(error) = self.ask(&Request::CancelSession) {
            debug!("cannot cancel the login: {error}");
            self.stream = None;
        }
    }

    /// Goes through the login with `password`, starting the session picked as it was sent; what
    /// greetd said in the end.
    fn log_in(&mut self, password: &Password) -> io::Result<Verdict> {
        let picked = self.chosen.load(Ordering::Relaxed);
        let user = self.user.clone();
        let mut reply = self.ask(&Request::CreateSession { username: &user })?;
        let mut answered = false;
        let mut complaint = None;
        loop {
            reply = match reply {
                Reply::Success => return self.start(picked),
                Reply::Error {
                    error_type,
                    description,
                } => {
                    self.cancel();
                    if error_type == "auth_error" {
                        debug!(description, "greetd said no");
                        return Ok(complaint.map_or(Verdict::Wrong, Verdict::Failed));
                    }
                    return Ok(Verdict::Failed(description));
                }
                Reply::AuthMessage {
                    auth_message_type,
                    auth_message,
                } => match auth_message_type.as_str() {
                    "secret" if !answered => {
                        answered = true;
                        let typed = std::str::from_utf8(password.bytes()).unwrap_or_default();
                        let answer = Request::PostAuthMessageResponse {
                            response: Some(typed),
                        };
                        self.ask(&answer)?
                    }
                    "info" | "error" => {
                        let message = auth_message.trim();
                        if auth_message_type == "info" {
                            debug!(message, "greetd tells");
                        } else if complaint.is_none() && !message.is_empty() {
                            complaint = Some(message.to_owned());
                        }
                        self.ask(&Request::PostAuthMessageResponse { response: None })?
                    }
                    _ => {
                        // Asked something only a password field cannot answer.
                        self.cancel();
                        let asked = auth_message.trim().trim_end_matches(':').to_owned();
                        return Ok(Verdict::Failed(format!("Cannot answer {asked}")));
                    }
                },
            };
        }
    }

    /// Has greetd start the session at `index`, once the greeter is gone.
    fn start(&mut self, index: usize) -> io::Result<Verdict> {
        let Some(session) = self.sessions.get(index).cloned() else {
            self.cancel();
            return Ok(Verdict::Failed("There is no session to start".to_owned()));
        };
        let env = session.env();
        let cmd: Vec<String> = session.exec.iter().map(|word| quoted(word)).collect();
        match self.ask(&Request::StartSession {
            cmd: &cmd,
            env: &env,
        })? {
            Reply::Success => {
                info!(session = session.desktop, "the session starts");
                if let Err(error) = sessions::remember(&session, &self.state) {
                    warn!("cannot note down the session: {error}");
                }
                (self.started)();
                Ok(Verdict::Right)
            }
            Reply::Error { description, .. } => {
                self.cancel();
                Ok(Verdict::Failed(description))
            }
            Reply::AuthMessage { .. } => {
                self.cancel();
                Ok(Verdict::Failed(
                    "greetd asked more after the password".to_owned(),
                ))
            }
        }
    }
}

impl Authenticator for Greetd {
    fn check(&mut self, password: &Password) -> Verdict {
        match self.log_in(password) {
            Ok(verdict) => verdict,
            Err(error) => {
                warn!("cannot reach greetd: {error}");
                self.stream = None;
                Verdict::Failed("Cannot reach greetd".to_owned())
            }
        }
    }
}

#[cfg(test)]
#[path = "greetd_test.rs"]
mod tests;
