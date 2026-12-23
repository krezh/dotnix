use std::{
    ffi::OsStr,
    fs,
    io::Read,
    path::Path,
    process::{Command, Output, Stdio},
    thread,
    time::{Duration, Instant},
};

use rustix::fs::{CWD, Mode, OFlags, mkfifoat, open};

use super::{CHILD, HELD, SOCK, Tries, WANTED, hand_off, ready, run};
use crate::greet::sessions;

/// Where the test run as a child is told its sessions are.
const SESSIONS: &str = "ISLAND_GREET_RUN_TEST_SESSIONS";
const AS_CHILD: &str = "greet::run::tests::runs_island_greet_for_another_test";

fn folder(name: &str) -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!("island-greet-{name}-{}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    root
}

#[test]
fn a_login_screen_that_keeps_stopping_becomes_plain() {
    let soon = Duration::from_secs(1);
    let mut tries = Tries::default();
    tries.stopped(soon);
    assert!(!tries.plain);
    tries.stopped(HELD);
    tries.stopped(soon);
    assert!(!tries.plain);
    tries.stopped(soon);
    assert!(tries.plain);
    tries.stopped(HELD);
    assert!(tries.plain);
}

fn session(folder: &Path) {
    fs::write(
        folder.join("niri.desktop"),
        "[Desktop Entry]\nName=Niri\nExec=niri-session\n",
    )
    .unwrap();
}

#[test]
fn only_greetd_lets_it_lock() {
    let root = folder("ready");
    let sock = Some(OsStr::new("/run/greetd.sock"));

    let unset = ready(None, &root, &[]).unwrap_err();
    assert_eq!(
        unset.plain(),
        "cannot log in without greetd, as GREETD_SOCK is not set"
    );
    assert_eq!(unset.hints.len(), 2);
    let empty = ready(Some(OsStr::new("")), &root, &[]).unwrap_err();
    assert_eq!(empty.plain(), unset.plain());
    assert_eq!(ready(sock, &root, &[]), Ok(()));

    session(&root);
    let found = sessions::read(&root);
    assert_eq!(ready(None, &root, &found).unwrap_err().hints.len(), 1);
    assert_eq!(ready(sock, &root, &found), Ok(()));
    fs::remove_dir_all(root).unwrap();
}

/// Does nothing unless another test runs it as a child, telling it where its sessions are.
#[test]
fn runs_island_greet_for_another_test() {
    let Some(sessions) = std::env::var_os(SESSIONS) else {
        return;
    };
    let args = ["--user", "me", "--sessions"].map(str::to_owned);
    let mut args = args.to_vec();
    args.push(sessions.into_string().unwrap());
    std::process::exit(run(args));
}

/// `island greet` run with no Wayland and no greetd but `sock`, as a child that is killed if it
/// does not end soon.
fn greet(sessions: &Path, sock: Option<&str>) -> Output {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args(["--exact", AS_CHILD, "--nocapture", "--test-threads=1"])
        .env(SESSIONS, sessions)
        .env_remove(SOCK)
        .env_remove(CHILD)
        .env_remove("WAYLAND_DISPLAY")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(sock) = sock {
        command.env(SOCK, sock);
    }
    let mut child = command.spawn().unwrap();
    let begun = Instant::now();
    while child.try_wait().unwrap().is_none() {
        if begun.elapsed() > Duration::from_secs(10) {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("island greet went on without greetd");
        }
        thread::sleep(Duration::from_millis(20));
    }
    child.wait_with_output().unwrap()
}

#[test]
fn island_greet_will_not_lock_without_greetd() {
    let root = folder("run");
    session(&root);
    for sock in [None, Some("")] {
        let out = greet(&root, sock);
        let said = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(2), "{sock:?}: {said}");
        assert!(said.contains("GREETD_SOCK"), "{said}");
        assert!(said.contains("--preview"), "{said}");
    }
    fs::remove_dir_all(root).unwrap();
}

/// Long enough that a test waiting for all of it would show.
const LONG: Duration = Duration::from_secs(30);

fn want(root: &Path) -> std::path::PathBuf {
    let want = root.join(WANTED);
    mkfifoat(CWD, &want, Mode::RUSR | Mode::WUSR).unwrap();
    want
}

#[test]
fn greetd_hears_of_the_login_and_the_picture_stays_until_it_wants_another() {
    let root = folder("handoff");
    let pipe = want(&root);
    let reading = OFlags::RDONLY | OFlags::NONBLOCK;
    let mut greetd = fs::File::from(open(&pipe, reading, Mode::empty()).unwrap());
    let begun = Instant::now();
    let again = thread::spawn({
        let root = root.clone();
        move || {
            thread::sleep(Duration::from_millis(200));
            fs::remove_file(&pipe).unwrap();
            thread::sleep(Duration::from_millis(300));
            want(&root);
        }
    });
    hand_off(&root, LONG);
    assert!(begun.elapsed() >= Duration::from_millis(500));
    assert!(begun.elapsed() < LONG);
    again.join().unwrap();
    let mut heard = String::new();
    greetd.read_to_string(&mut heard).unwrap();
    assert_eq!(heard, "started\n");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn the_picture_is_let_go_of_in_time_with_no_greetd_waiting() {
    let root = folder("handoff-alone");
    want(&root);
    let begun = Instant::now();
    hand_off(&root, Duration::from_millis(200));
    assert!(begun.elapsed() >= Duration::from_millis(200));
    assert!(begun.elapsed() < Duration::from_secs(5));
    fs::remove_dir_all(root).unwrap();
}
