//! `island screensaver`: plays until something is touched or the session is locked.

use std::{
    os::unix::process::CommandExt,
    process::{Child, Command, Stdio},
    sync::mpsc,
    time::Duration,
};

use futures::channel::mpsc::unbounded;
use tracing::{error, info, warn};

use super::{
    app,
    playing::{self, Playing},
};
use crate::{cli, config, logging, session_lock};

pub const OPTIONS: &[cli::Opt] = &[];
/// Starting waits no longer than this for logind to say whether the session is locked.
const SAID_WITHIN: Duration = Duration::from_secs(1);

/// What `island screensaver` exits with.
pub fn run(args: Vec<String>) -> i32 {
    if args.iter().any(|arg| arg == "-h" || arg == "--help") {
        cli::print_help(Some("screensaver"));
        return 0;
    }
    if let Err(mistake) = cli::parse_options(OPTIONS, args, "island screensaver", &[]) {
        cli::print_error(&mistake.lines());
        return 2;
    }
    logging::start_beside();
    match play() {
        Ok(()) => 0,
        Err(reason) => {
            error!("{reason}");
            1
        }
    }
}

/// Plays the screensaver from another process of island's, as being idle does.
pub fn start() -> std::io::Result<Child> {
    Command::new("/proc/self/exe")
        .arg0("island")
        .arg("screensaver")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .spawn()
}

fn play() -> Result<(), String> {
    let settings = config::load(None).map_or_else(
        |error| {
            warn!("playing without the config: {error}");
            super::Settings::default()
        },
        |config| {
            logging::follow_config(&config.log.level);
            config.screensaver
        },
    );
    let playing = Playing::new();
    let Some(_held) = playing::hold(playing)? else {
        info!("the screensaver is already playing");
        return Ok(());
    };
    let (first, said) = mpsc::channel();
    let (locks, locked) = unbounded();
    session_lock::listen(move |locked| {
        let _ = first.send(locked);
        if locked {
            let _ = locks.unbounded_send(());
        }
    });
    // Under the lock nothing would be seen of it, nor could anything end it.
    if said.recv_timeout(SAID_WITHIN).unwrap_or(false) {
        info!("the session is locked, so nothing plays");
        return Ok(());
    }
    app::run(settings, playing, locked)
}
