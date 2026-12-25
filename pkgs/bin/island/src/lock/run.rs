//! `island lock`: one process that locks the screen, and one that starts another if it crashes,
//! hangs or cannot lock at all. The compositor keeps a screen locked whose lock is gone, so there
//! must always be one to unlock it.

#![forbid(unsafe_code)]

use std::{
    env,
    fs::File,
    io::{BufRead, BufReader, Write},
    os::unix::process::CommandExt,
    path::PathBuf,
    process::{Child, Command, ExitStatus, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use rustix::event::{PollFd, PollFlags};
use tracing::{debug, error, info, warn};
use wayland_client::Connection;

use super::{
    app::{self, Start},
    auth::{Authenticator, Checker, Rehearsal},
    course::{Course, End, Next},
    greeting::Greeting,
    pam::Pam,
    plain, scope, session, sleep, watchdog,
};
use crate::{
    cli::{self, Line, Mistake, Tone},
    config, logging, only, profile,
};

/// Tells the process that locks from the one that minds it, and whether one locked before it.
const CHILD: &str = "ISLAND_LOCK_CHILD";
const FIRST: &str = "first";
const AGAIN: &str = "again";
/// Set where the lock must not show the windows, not even as they go.
const HIDDEN: &str = "ISLAND_LOCK_HIDDEN";
/// Set where the lock has to do without the graphics card.
const PLAIN: &str = "ISLAND_LOCK_PLAIN";
/// This program, even where its file has been replaced or cleaned away since.
const ITSELF: &str = "/proc/self/exe";
/// What the one that locks exits with where another try would change nothing.
const REFUSED: i32 = 3;
/// What the one that locks says once it has.
const LOCKED: &str = "locked";
/// And once it can no longer be taken back without the password, which the one minding it passes
/// on where [`TELLS`] is set.
pub const SAFE: &str = "safe";
/// Set where whoever started the lock waits to hear it is [`SAFE`].
const TELLS: &str = "ISLAND_LOCK_TELLS";
/// And once the session is open again, from when on it can be locked anew.
const UNLOCKED: &str = "unlocked";
const LEAVING: &str = "leaving";
const LEAVES: &str = "lock-leaving";
const LEFT_WITHIN: Duration = Duration::from_secs(4);
const LOOK_AGAIN: Duration = Duration::from_millis(30);
/// The session is told it is open within this, or not at all.
const TOLD_WITHIN: Duration = Duration::from_secs(2);
/// A compositor that stopped is seen to be gone within this.
const GONE_WITHIN: Duration = Duration::from_millis(150);
/// A lock that crashes at once is started again no sooner than this.
const PACE: Duration = Duration::from_secs(1);

pub const OPTIONS: &[cli::Opt] = &[cli::Opt {
    long: "grace",
    short: None,
    value: Some(("seconds", cli::Kind::Number)),
    about: "How long any key or movement still takes the lock back, over the config's",
}];

/// Why the one that locks stopped without unlocking.
pub enum Stopped {
    /// The compositor or PAM would not have it.
    Refused(String),
    Broke(String),
}

impl Stopped {
    pub fn refused() -> Self {
        Self::Refused("the compositor refused to lock, so something else has".to_owned())
    }
}

impl From<String> for Stopped {
    fn from(reason: String) -> Self {
        Self::Broke(reason)
    }
}

fn grace(args: &[String]) -> Result<Option<Duration>, Mistake> {
    let parsed = cli::parse_options(OPTIONS, args.iter().cloned(), "island lock", &[])?;
    let Some((opt, value)) = parsed.into_iter().next_back() else {
        return Ok(None);
    };
    let value = value.unwrap_or_default();
    match value.parse().map(Duration::try_from_secs_f32) {
        Ok(Ok(grace)) => Ok(Some(grace)),
        _ => Err(Mistake::new(
            Line::new()
                .push(Tone::Command, opt.spelled())
                .plain(" needs a number of seconds, got ")
                .push(Tone::Strong, value),
        )),
    }
}

/// What `island lock` exits with.
pub fn run(args: Vec<String>) -> i32 {
    if args.iter().any(|arg| arg == "-h" || arg == "--help") {
        cli::print_help(Some("lock"));
        return 0;
    }
    let grace = match grace(&args) {
        Ok(grace) => grace,
        Err(mistake) => {
            cli::print_error(&mistake.lines());
            return 2;
        }
    };
    logging::start_beside();
    let done = match env::var(CHILD) {
        Ok(which) => watchdog::Watchdog::start(Instant::now())
            .map_err(Stopped::Broke)
            .and_then(|watchdog| lock(grace, which == AGAIN, watchdog)),
        Err(_) => mind(&args).map_err(Stopped::Broke),
    };
    let (code, reason) = match done {
        Ok(()) => return 0,
        Err(Stopped::Broke(reason)) => (1, reason),
        Err(Stopped::Refused(reason)) => (REFUSED, reason),
    };
    error!("{reason}");
    code
}

/// Tells the one minding this, which may be gone.
fn tell(word: &str) {
    let mut out = std::io::stdout();
    let _ = writeln!(out, "{word}").and_then(|()| out.flush());
}

/// Locks the screen from another process of island's, without showing the windows. It says
/// [`SAFE`] once the screen is locked, and ends without saying so where another lock already is.
pub fn start_hidden() -> std::io::Result<Child> {
    Command::new(ITSELF)
        .arg0("island")
        .args(["lock", "--grace", "0"])
        .env(HIDDEN, "1")
        .env(TELLS, "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
}

/// Locks the screen from another process of island's, as being idle does, with `grace` in which
/// any key or movement still takes it back. It outlives whoever started it.
pub fn start_idle(grace: Duration) -> std::io::Result<Child> {
    Command::new(ITSELF)
        .arg0("island")
        .args(["lock", "--grace", &grace.as_secs_f32().to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .spawn()
}

/// Locks the screen, in the process that does.
fn lock(grace: Option<Duration>, again: bool, watchdog: watchdog::Watchdog) -> Result<(), Stopped> {
    let plain = env::var_os(PLAIN).is_some();
    // A mistake in the config must not leave the screen open, nor may reading it hold up the lock
    // that is there for when all else fails.
    let settings = if plain {
        config::Config::default()
    } else {
        config::load(None).unwrap_or_else(|error| {
            warn!("locking without the config: {error}");
            config::Config::default()
        })
    };
    if !plain {
        logging::follow_config(&settings.log.level);
    }
    let (settings, screensaver) = (settings.lock, settings.screensaver);
    let checker = if profile::preview() {
        Checker::new(Rehearsal)
    } else {
        Checker::new(Pam::new().map_err(Stopped::Refused)?)
    };
    let grace = if again {
        Duration::ZERO
    } else {
        grace.unwrap_or_else(|| {
            Duration::try_from_secs_f32(settings.grace).unwrap_or(Duration::ZERO)
        })
    };
    let hints = (!profile::preview()).then(session::Hints::start);
    let locked = {
        let hints = hints.clone();
        Box::new(move || {
            tell(LOCKED);
            if plain {
                tell(SAFE);
            }
            if let Some(hints) = &hints {
                hints.say(true);
            }
        })
    };
    let (told, telling) = mpsc::channel();
    let unlocked = Box::new(move || {
        if plain {
            tell(LEAVING);
        }
        let said = hints.map(|hints| hints.say(false));
        thread::spawn(move || {
            if let Some(said) = said {
                let _ = said.recv_timeout(TOLD_WITHIN);
            }
            tell(UNLOCKED);
            let _ = told.send(());
        });
    });
    if plain {
        plain::run(locked, unlocked, checker, watchdog, false)?;
    } else {
        app::run(
            Start {
                settings,
                screensaver,
                grace,
                hidden: again || env::var_os(HIDDEN).is_some(),
                locked,
                safe: Box::new(|| tell(SAFE)),
                leaving: Box::new(|| tell(LEAVING)),
                unlocked,
                greeting: None,
            },
            checker,
            watchdog,
        )?;
    }
    let _ = telling.recv_timeout(TOLD_WITHIN);
    Ok(())
}

/// Shows the lock as a login screen until `authenticator` lets someone in, in the process that
/// does. Nothing here keeps it going if it stops; whoever started it does. A plain one needs
/// neither the graphics card nor the config, and shows nothing of `greeting`.
pub fn greet(
    greeting: Greeting,
    authenticator: impl Authenticator,
    config: Option<PathBuf>,
    plain: bool,
) -> Result<(), String> {
    let watchdog = watchdog::Watchdog::start(Instant::now())?;
    let checker = if profile::preview() {
        Checker::new(Rehearsal)
    } else {
        Checker::new(authenticator)
    };
    let done = if plain {
        plain::run(Box::new(|| {}), Box::new(|| {}), checker, watchdog, true)
    } else {
        greet_in_full(greeting, checker, config, watchdog)
    };
    done.map_err(|stopped| match stopped {
        Stopped::Refused(reason) | Stopped::Broke(reason) => reason,
    })
}

fn greet_in_full(
    greeting: Greeting,
    checker: Checker,
    config: Option<PathBuf>,
    watchdog: watchdog::Watchdog,
) -> Result<(), Stopped> {
    let settings = config::load(config).unwrap_or_else(|error| {
        warn!("greeting without the config: {error}");
        config::Config::default()
    });
    logging::follow_config(&settings.log.level);
    app::run(
        Start {
            settings: settings.lock,
            screensaver: settings.screensaver,
            grace: Duration::ZERO,
            hidden: true,
            locked: Box::new(|| {}),
            safe: Box::new(|| {}),
            leaving: Box::new(|| {}),
            unlocked: Box::new(|| {}),
            greeting: Some(greeting),
        },
        checker,
        watchdog,
    )
}

/// Whether the compositor at the other end of `connection` is gone, and what it locked with it.
fn gone(connection: &Connection) -> bool {
    let backend = connection.backend();
    // An empty mask ignores normal traffic while we wait for a disconnect.
    let mut fds = [PollFd::from_borrowed_fd(
        backend.poll_fd(),
        PollFlags::empty(),
    )];
    matches!(
        crate::time::poll_until(&mut fds, Instant::now() + GONE_WITHIN),
        Ok(1)
    )
}

fn start(args: &[String], again: bool, plain: bool) -> std::io::Result<Child> {
    let mut command = Command::new(ITSELF);
    command.arg0("island");
    if profile::preview() {
        command.arg("--preview");
    }
    if plain {
        command.env(PLAIN, "1");
    }
    command
        .arg("lock")
        .args(args)
        .env(CHILD, if again { AGAIN } else { FIRST })
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
}

fn end_of(status: ExitStatus) -> End {
    match status.code() {
        Some(0) => End::Unlocked,
        Some(REFUSED) => End::Refused,
        _ => End::Broke,
    }
}

fn hold_alone(waits: bool) -> Result<Option<File>, String> {
    let until = Instant::now() + LEFT_WITHIN;
    loop {
        let leaving = waits && only::held(LEAVES).is_some();
        let held = only::hold("lock")?;
        if held.is_some() || !leaving || Instant::now() >= until {
            return Ok(held);
        }
        thread::sleep(LOOK_AGAIN);
    }
}

/// Keeps the screen locked until it is unlocked, however often the process that locks it dies.
fn mind(args: &[String]) -> Result<(), String> {
    // Taken first, so that whoever finds this lock already there can count on it to hold sleep
    // back until it is safe.
    let (mut held, refused) = if profile::preview() {
        (None, None)
    } else {
        match sleep::hold_now() {
            Ok(held) => (Some(held), None),
            Err(error) => (None, Some(error)),
        }
    };
    // Only there to tell early that the screen is locked; the compositor refuses a second lock.
    let tells = env::var_os(TELLS).is_some();
    let mut only = match hold_alone(tells) {
        Ok(Some(only)) => Some(only),
        Ok(None) => {
            info!("the screen is already locked");
            return Ok(());
        }
        Err(error) => {
            warn!("cannot tell whether the screen is being locked already: {error}");
            None
        }
    };
    match refused {
        Some(error) if tells => debug!("whoever locks the screen holds sleep back: {error}"),
        Some(error) => warn!("cannot hold sleep back while the screen locks: {error}"),
        None => {}
    }
    let connection =
        Connection::connect_to_env().map_err(|error| format!("no Wayland display: {error}"))?;
    let mut course = Course::default();
    let mut plain = env::var_os(PLAIN).is_some();
    let mut leaves = None;
    let mut scoped = false;
    loop {
        let started = Instant::now();
        let mut locked = false;
        let mut open = false;
        let ended = start(args, course.locked, plain).and_then(|mut child| {
            if !scoped {
                scope::leave(vec![std::process::id(), child.id()]);
                scoped = true;
            }
            if let Some(output) = child.stdout.take() {
                for line in BufReader::new(output).lines().map_while(Result::ok) {
                    locked |= line == LOCKED;
                    if line == SAFE {
                        drop(held.take());
                        if tells {
                            tell(SAFE);
                        }
                    }
                    if line == LEAVING {
                        leaves = only::hold(LEAVES).ok().flatten();
                    }
                    if line == UNLOCKED {
                        // Only the glass is still on its way, which must not keep another lock out.
                        open = true;
                        only = None;
                        leaves = None;
                        drop(held.take());
                    }
                }
            }
            child.wait()
        });
        let end = match &ended {
            _ if open => End::Unlocked,
            Ok(status) => end_of(*status),
            Err(_) => End::Broke,
        };
        let next = course.after(end, locked, started.elapsed());
        if next != Next::Stop && course.locked && gone(&connection) {
            if !profile::preview() {
                session::hint(false);
            }
            return Err("the compositor is gone, and the lock with it".to_owned());
        }
        match next {
            Next::Stop => return Ok(()),
            Next::GiveUp => return Err("the screen could not be locked".to_owned()),
            Next::Again { plain: plainly } => {
                drop(leaves.take());
                // The first plain one comes at once, as nothing may be locked yet.
                let pause = if plainly && !plain {
                    Duration::ZERO
                } else {
                    PACE.saturating_sub(started.elapsed())
                };
                plain = plainly;
                let status =
                    ended.map_or_else(|error| error.to_string(), |ended| ended.to_string());
                warn!(
                    status,
                    plain, "the lock stopped without unlocking, starting another"
                );
                thread::sleep(pause);
            }
        }
    }
}
