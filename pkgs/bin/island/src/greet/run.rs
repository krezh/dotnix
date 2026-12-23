//! `island greet`: the login screen, inside an umbriel of its own. One process shows it, logs in and
//! then ends umbriel. The one that started it shows another if that stops, and ends umbriel itself
//! if that stops after logging in.
//!
//! greetd starts the session only once its greeter is gone. Where that is this umbriel, the screen
//! goes black in between. Where it only waits at a pipe in [`HANDOFF`], this umbriel is on a
//! terminal of its own and its last picture stays up until the session shows.

use std::{
    env,
    ffi::OsStr,
    io::{BufRead, BufReader, Write},
    os::unix::{fs::OpenOptionsExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Arc, atomic::AtomicUsize},
    thread,
    time::{Duration, Instant},
};

use serde_json::json;
use tracing::{error, info, warn};

use super::{
    greetd::{Greetd, SOCK},
    keep,
    sessions::{self, Session},
};
use crate::{
    cli::{self, Kind, Line, Mistake, Tone},
    compositor::umbriel_ipc,
    lock::{self, Greeting},
    logging, profile,
};

/// Tells the process that shows the login screen from the one that minds it.
const CHILD: &str = "ISLAND_GREET_CHILD";
/// What the one that shows it says once a session is to start.
const STARTED: &str = "started";
/// The folder greetd and a login screen on a terminal of its own meet in, if it is one.
const HANDOFF: &str = "ISLAND_GREET_HANDOFF";
/// The pipe in it that greetd waits at, there for as long as it wants a login.
const WANTED: &str = "want";
/// The last picture is held this long, unless greetd wants a login again.
const HOLDS: Duration = Duration::from_secs(10);
const LOOKS_EVERY: Duration = Duration::from_millis(50);
/// This program, even where its file has been replaced since.
const ITSELF: &str = "/proc/self/exe";
/// One that stops at once is started again no sooner than this.
const PACE: Duration = Duration::from_secs(1);
const PLAIN: &str = "ISLAND_GREET_PLAIN";
const HELD: Duration = Duration::from_secs(10);
const MOST_FAILED: u32 = 2;

pub const OPTIONS: &[cli::Opt] = &[
    cli::Opt {
        long: "user",
        short: None,
        value: Some(("name", Kind::Text)),
        about: "Who logs in",
    },
    cli::Opt {
        long: "sessions",
        short: None,
        value: Some(("folder", Kind::Path)),
        about: "Where the sessions' .desktop files are",
    },
    cli::Opt {
        long: "config",
        short: None,
        value: Some(("path", Kind::Path)),
        about: "The island config whose lock settings it takes",
    },
];

struct Asked {
    user: String,
    sessions: PathBuf,
    config: Option<PathBuf>,
}

fn asked(args: &[String]) -> Result<Asked, Mistake> {
    let parsed = cli::parse_options(OPTIONS, args.iter().cloned(), "island greet", &[])?;
    let (mut user, mut sessions, mut config) = (None, None, None);
    for (opt, value) in parsed {
        match opt.long {
            "user" => user = value,
            "sessions" => sessions = value.map(PathBuf::from),
            _ => config = value.map(PathBuf::from),
        }
    }
    let missing = |long: &str| {
        Mistake::new(
            Line::new()
                .push(Tone::Command, format!("--{long}"))
                .plain(" is needed"),
        )
    };
    Ok(Asked {
        user: user.ok_or_else(|| missing("user"))?,
        sessions: sessions.ok_or_else(|| missing("sessions"))?,
        config,
    })
}

/// What `island greet` exits with.
pub fn run(args: Vec<String>) -> i32 {
    let (asked, found) = match begin(&args, env::var_os(SOCK).as_deref()) {
        Ok(begun) => begun,
        Err(code) => return code,
    };
    logging::start_beside();
    let done = if env::var_os(CHILD).is_some() {
        show(asked, found)
    } else {
        mind(&args)
    };
    match done {
        Ok(()) => 0,
        Err(reason) => {
            error!("{reason}");
            1
        }
    }
}

/// What `island greet` was asked and the sessions it found, with greetd's socket at `sock`; or what
/// it exits with before it locks anything.
fn begin(args: &[String], sock: Option<&OsStr>) -> Result<(Asked, Vec<Session>), i32> {
    if args.iter().any(|arg| arg == "-h" || arg == "--help") {
        cli::print_help(Some("greet"));
        return Err(0);
    }
    let asked = asked(args).map_err(|mistake| {
        cli::print_error(&mistake.lines());
        2
    })?;
    let found = sessions::read(&asked.sessions);
    if !profile::preview()
        && let Err(mistake) = ready(sock, &asked.sessions, &found)
    {
        cli::print_error(&mistake.lines());
        return Err(2);
    }
    Ok((asked, found))
}

/// Whether greetd started it, with its socket at `sock`, so a screen locked can be logged out of;
/// `found` are the sessions in `folder`.
fn ready(sock: Option<&OsStr>, folder: &Path, found: &[Session]) -> Result<(), Mistake> {
    if sock.is_some_and(|sock| !sock.is_empty()) {
        return Ok(());
    }
    let mistake = Mistake::new(
        Line::new()
            .plain("cannot log in without greetd, as ")
            .push(Tone::Command, SOCK)
            .plain(" is not set"),
    )
    .hint(
        Line::new()
            .push(Tone::Faint, "To try it out, add ")
            .push(Tone::Command, "--preview"),
    );
    if found.is_empty() {
        let none = format!("There are no sessions in {} either", folder.display());
        return Err(mistake.hint(Line::new().push(Tone::Faint, none)));
    }
    Err(mistake)
}

/// Shows the login screen with the sessions `found`, in the process that does.
fn show(asked: Asked, found: Vec<Session>) -> Result<(), String> {
    if found.is_empty() {
        warn!(folder = %asked.sessions.display(), "there are no sessions to log into");
    }
    let state = keep::state();
    let chosen = Arc::new(AtomicUsize::new(sessions::last(&found, &state)));
    let kept = keep::kept(&asked.user);
    let face = Some(keep::face(&kept)).filter(|face| face.exists());
    let held = !profile::preview() && handoff().is_some();
    let holds = || {
        if let Err(reason) = leave() {
            error!("{reason}");
        }
    };
    let greeting = Greeting {
        name: asked.user.clone(),
        face,
        sessions: found.iter().map(|session| session.name.clone()).collect(),
        chosen: chosen.clone(),
        notes: Some(keep::notes(&kept)),
        holds: held.then(|| Box::new(holds) as Box<dyn FnOnce()>),
    };
    let started = Box::new(|| {
        let mut out = std::io::stdout();
        let _ = writeln!(out, "{STARTED}").and_then(|()| out.flush());
    });
    let greetd = Greetd::new(asked.user, found, (chosen, state), started);
    let plain = env::var_os(PLAIN).is_some();
    lock::greet(greeting, greetd, asked.config, plain)?;
    if held && !plain { Ok(()) } else { leave() }
}

#[derive(Default)]
struct Tries {
    failed: u32,
    plain: bool,
}

impl Tries {
    fn stopped(&mut self, ran: Duration) {
        self.failed = if ran >= HELD { 0 } else { self.failed + 1 };
        self.plain |= self.failed >= MOST_FAILED;
    }
}

/// Keeps a login screen up until a session is to start.
fn mind(args: &[String]) -> Result<(), String> {
    let mut tries = Tries::default();
    loop {
        let begun = Instant::now();
        let mut command = Command::new(ITSELF);
        command.arg0("island");
        if profile::preview() {
            command.arg("--preview");
        }
        if tries.plain {
            command.env(PLAIN, "1");
        }
        let mut child = command
            .arg("greet")
            .args(args)
            .env(CHILD, "1")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|error| format!("cannot show the login screen: {error}"))?;
        let mut started = false;
        if let Some(out) = child.stdout.take() {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                started |= line == STARTED;
            }
        }
        let status = child.wait();
        if status.as_ref().is_ok_and(|status| status.success()) {
            return Ok(());
        }
        if started {
            warn!("the login screen stopped once a session was to start, so its umbriel ends here");
            return leave();
        }
        let status = status.map_or_else(|error| error.to_string(), |status| status.to_string());
        tries.stopped(begun.elapsed());
        warn!(
            status,
            plain = tries.plain,
            "the login screen stopped, showing another"
        );
        thread::sleep(PACE.saturating_sub(begun.elapsed()));
    }
}

fn handoff() -> Option<PathBuf> {
    env::var_os(HANDOFF)
        .filter(|folder| !folder.is_empty())
        .map(PathBuf::from)
}

/// Tells greetd at `folder` to start the session, and waits until that has had the time to take
/// the screen over.
fn hand_off(folder: &Path, holds: Duration) {
    let wanted = folder.join(WANTED);
    let told = std::fs::OpenOptions::new()
        .write(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(&wanted)
        .and_then(|mut pipe| writeln!(pipe, "{STARTED}"));
    if let Err(error) = told {
        warn!("cannot tell greetd to start the session: {error}");
    }
    info!("holding the last picture until the session shows");
    let until = Instant::now() + holds;
    let mut taken = false;
    while Instant::now() < until {
        let there = wanted.exists();
        if taken && there {
            return;
        }
        taken |= !there;
        thread::sleep(LOOKS_EVERY);
    }
}

/// Ends the umbriel the login screen is in, so greetd starts the session.
fn leave() -> Result<(), String> {
    if profile::preview() {
        return Ok(());
    }
    if let Some(folder) = handoff() {
        hand_off(&folder, HOLDS);
    }
    info!("a session is to start, so the login screen's umbriel ends");
    umbriel_ipc::action("session-quit", json!({ "skip_confirmation": true }))
        .map_err(|error| format!("cannot end the login screen's umbriel: {error}"))
}

#[cfg(test)]
#[path = "run_test.rs"]
mod tests;
