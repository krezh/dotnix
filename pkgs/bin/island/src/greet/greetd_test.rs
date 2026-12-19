use std::{
    io::{ErrorKind, Read, Write},
    os::unix::net::UnixStream,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread::{self, JoinHandle},
};

use super::{Greetd, Reply, Request, framed, quoted, receive};
use crate::{
    greet::sessions::Session,
    lock::{Authenticator, Password, Verdict},
};

const SECRET: &str =
    r#"{"type":"auth_message","auth_message_type":"secret","auth_message":"Password: "}"#;
const SUCCESS: &str = r#"{"type":"success"}"#;
const CREATE: &str = r#"{"type":"create_session","username":"me"}"#;
const ANSWER: &str = r#"{"type":"post_auth_message_response","response":"pw"}"#;
const NOTHING: &str = r#"{"type":"post_auth_message_response"}"#;
const START: &str = r#"{"type":"start_session","cmd":["start","'My Session'"],"env":["XDG_SESSION_TYPE=wayland","XDG_SESSION_DESKTOP=niri"]}"#;
const CANCEL: &str = r#"{"type":"cancel_session"}"#;

fn write_frame(stream: &mut UnixStream, body: &str) {
    stream
        .write_all(&(body.len() as u32).to_ne_bytes())
        .unwrap();
    stream.write_all(body.as_bytes()).unwrap();
}

/// Plays greetd: reads each request it expects, tells `heard` of it and answers it.
fn fake(
    mut stream: UnixStream,
    script: Vec<(&'static str, &'static str)>,
    heard: impl Fn(&str) + Send + 'static,
) -> JoinHandle<()> {
    thread::spawn(move || {
        for (expected, reply) in script {
            let mut length = [0; 4];
            stream.read_exact(&mut length).unwrap();
            let mut body = vec![0; u32::from_ne_bytes(length) as usize];
            stream.read_exact(&mut body).unwrap();
            assert_eq!(String::from_utf8(body).unwrap(), expected);
            heard(expected);
            write_frame(&mut stream, reply);
        }
    })
}

struct Login {
    greetd: Greetd,
    started: Arc<AtomicBool>,
    state: PathBuf,
    greetd_side: JoinHandle<()>,
}

/// Logs in with two sessions to start, the second being the one meant.
fn login_with(
    name: &str,
    chosen: Arc<AtomicUsize>,
    script: Vec<(&'static str, &'static str)>,
    heard: impl Fn(&str) + Send + 'static,
) -> Login {
    let (ours, theirs) = UnixStream::pair().unwrap();
    let state = std::env::temp_dir().join(format!("island-greetd-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&state).unwrap();
    let other = Session {
        name: "Plasma".to_owned(),
        exec: vec!["other".to_owned()],
        desktop: "plasma".to_owned(),
        names: String::new(),
    };
    let session = Session {
        name: "Niri".to_owned(),
        exec: vec!["start".to_owned(), "My Session".to_owned()],
        desktop: "niri".to_owned(),
        names: String::new(),
    };
    let started = Arc::new(AtomicBool::new(false));
    let told = started.clone();
    let mut greetd = Greetd::new(
        "me".to_owned(),
        vec![other, session],
        (chosen, state.clone()),
        Box::new(move || told.store(true, Ordering::Relaxed)),
    );
    greetd.stream = Some(ours);
    Login {
        greetd,
        started,
        state,
        greetd_side: fake(theirs, script, heard),
    }
}

fn login(name: &str, chosen: usize, script: Vec<(&'static str, &'static str)>) -> Login {
    login_with(name, Arc::new(AtomicUsize::new(chosen)), script, |_| {})
}

fn attempt(login: &mut Login) -> Verdict {
    let mut password = Password::new().unwrap();
    password.push("pw");
    login.greetd.check(&password)
}

fn check(mut login: Login) -> (Verdict, bool) {
    let verdict = attempt(&mut login);
    login.greetd_side.join().unwrap();
    std::fs::remove_dir_all(&login.state).unwrap();
    (verdict, login.started.load(Ordering::Relaxed))
}

#[test]
fn logs_in_and_starts_the_chosen_session() {
    let login = login(
        "right",
        1,
        vec![(CREATE, SECRET), (ANSWER, SUCCESS), (START, SUCCESS)],
    );
    assert_eq!(check(login), (Verdict::Right, true));
}

#[test]
fn starts_the_session_picked_when_the_password_was_sent() {
    let chosen = Arc::new(AtomicUsize::new(1));
    let picks = chosen.clone();
    let login = login_with(
        "picked",
        chosen,
        vec![(CREATE, SECRET), (ANSWER, SUCCESS), (START, SUCCESS)],
        move |heard| {
            if heard == ANSWER {
                picks.store(0, Ordering::Relaxed);
            }
        },
    );
    assert_eq!(check(login), (Verdict::Right, true));
}

#[test]
fn passes_on_an_error_greetd_tells_before_the_password() {
    let locked =
        r#"{"type":"auth_message","auth_message_type":"error","auth_message":"Account locked "}"#;
    let wrong = r#"{"type":"error","error_type":"auth_error","description":"no"}"#;
    let login = login(
        "said",
        1,
        vec![
            (CREATE, locked),
            (NOTHING, SECRET),
            (ANSWER, wrong),
            (CANCEL, SUCCESS),
        ],
    );
    assert_eq!(
        check(login),
        (Verdict::Failed("Account locked".to_owned()), false)
    );
}

#[test]
fn a_notice_before_the_password_still_says_it_is_wrong() {
    let info = r#"{"type":"auth_message","auth_message_type":"info","auth_message":"Hello "}"#;
    let wrong = r#"{"type":"error","error_type":"auth_error","description":"no"}"#;
    let login = login(
        "notice",
        1,
        vec![
            (CREATE, info),
            (NOTHING, SECRET),
            (ANSWER, wrong),
            (CANCEL, SUCCESS),
        ],
    );
    assert_eq!(check(login), (Verdict::Wrong, false));
}

#[test]
fn keeps_the_first_of_many_errors_and_tries_again_afresh() {
    let empty = r#"{"type":"auth_message","auth_message_type":"error","auth_message":" "}"#;
    let first = r#"{"type":"auth_message","auth_message_type":"error","auth_message":"First"}"#;
    let later = r#"{"type":"auth_message","auth_message_type":"error","auth_message":"Later"}"#;
    let wrong = r#"{"type":"error","error_type":"auth_error","description":"no"}"#;
    let mut script = vec![(CREATE, empty), (NOTHING, first)];
    script.extend(std::iter::repeat_n((NOTHING, later), 500));
    script.extend([
        (NOTHING, SECRET),
        (ANSWER, wrong),
        (CANCEL, SUCCESS),
        (CREATE, SECRET),
        (ANSWER, SUCCESS),
        (START, SUCCESS),
    ]);
    let mut login = login("many", 1, script);
    assert_eq!(attempt(&mut login), Verdict::Failed("First".to_owned()));
    assert!(login.greetd.stream.is_some());
    assert_eq!(check(login), (Verdict::Right, true));
}

#[test]
fn a_second_password_asked_for_is_not_answered() {
    let again =
        r#"{"type":"auth_message","auth_message_type":"secret","auth_message":"New password: "}"#;
    let login = login(
        "again",
        1,
        vec![(CREATE, SECRET), (ANSWER, again), (CANCEL, SUCCESS)],
    );
    assert_eq!(
        check(login),
        (
            Verdict::Failed("Cannot answer New password".to_owned()),
            false
        )
    );
}

#[test]
fn a_wrong_password_cancels_the_login() {
    let wrong = r#"{"type":"error","error_type":"auth_error","description":"no"}"#;
    let login = login(
        "wrong",
        1,
        vec![(CREATE, SECRET), (ANSWER, wrong), (CANCEL, SUCCESS)],
    );
    assert_eq!(check(login), (Verdict::Wrong, false));
}

#[test]
fn other_errors_are_told_as_greetd_words_them() {
    let broken = r#"{"type":"error","error_type":"error","description":"broken"}"#;
    let login = login("error", 1, vec![(CREATE, broken), (CANCEL, SUCCESS)]);
    assert_eq!(check(login), (Verdict::Failed("broken".to_owned()), false));
}

#[test]
fn what_a_password_cannot_answer_cancels_the_login() {
    let code = r#"{"type":"auth_message","auth_message_type":"visible","auth_message":"Code: "}"#;
    let login = login("code", 1, vec![(CREATE, code), (CANCEL, SUCCESS)]);
    assert_eq!(
        check(login),
        (Verdict::Failed("Cannot answer Code".to_owned()), false)
    );
}

#[test]
fn a_session_that_will_not_start_cancels_the_login() {
    let refused = r#"{"type":"error","error_type":"error","description":"cannot start"}"#;
    let login = login(
        "refused",
        1,
        vec![
            (CREATE, SECRET),
            (ANSWER, SUCCESS),
            (START, refused),
            (CANCEL, SUCCESS),
        ],
    );
    assert_eq!(
        check(login),
        (Verdict::Failed("cannot start".to_owned()), false)
    );
}

#[test]
fn no_session_to_start_cancels_the_login() {
    let login = login(
        "none",
        3,
        vec![(CREATE, SECRET), (ANSWER, SUCCESS), (CANCEL, SUCCESS)],
    );
    assert_eq!(
        check(login),
        (
            Verdict::Failed("There is no session to start".to_owned()),
            false
        )
    );
}

#[test]
fn a_reply_too_long_to_be_greetd_is_refused() {
    let (mut ours, mut theirs) = UnixStream::pair().unwrap();
    theirs.write_all(&u32::MAX.to_ne_bytes()).unwrap();
    let error = receive(&mut ours).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::InvalidData);
}

#[test]
fn a_reply_too_long_drops_the_connection() {
    let (ours, mut theirs) = UnixStream::pair().unwrap();
    let mut greetd = Greetd::new(
        "me".to_owned(),
        Vec::new(),
        (Arc::new(AtomicUsize::new(0)), PathBuf::new()),
        Box::new(|| {}),
    );
    greetd.stream = Some(ours);
    theirs.write_all(&u32::MAX.to_ne_bytes()).unwrap();
    let verdict = greetd.check(&Password::new().unwrap());
    assert_eq!(verdict, Verdict::Failed("Cannot reach greetd".to_owned()));
    assert!(greetd.stream.is_none());
}

fn body(request: &Request<'_>) -> String {
    let framed = framed(request).unwrap();
    let length = u32::from_ne_bytes(framed[..4].try_into().unwrap()) as usize;
    assert_eq!(length, framed.len() - 4);
    String::from_utf8(framed[4..].to_vec()).unwrap()
}

#[test]
fn a_frame_is_made_the_size_it_needs() {
    let frame = framed(&Request::PostAuthMessageResponse {
        response: Some("a \"pass\" \\ word ü"),
    })
    .unwrap();
    assert_eq!(frame.0.capacity(), frame.len());
}

#[test]
fn the_shell_reads_back_the_words_of_a_session() {
    let words = [
        "/opt/My Apps/start",
        "",
        "$HOME",
        "it's",
        "`date`",
        "--plain=1",
    ];
    let joined = words.map(quoted).join(" ");
    assert_eq!(
        joined,
        r#"'/opt/My Apps/start' '' '$HOME' 'it'\''s' '`date`' --plain=1"#
    );
    let printed = std::process::Command::new("/bin/sh")
        .args(["-c", &format!("printf '%s\\0' {joined}")])
        .output()
        .unwrap();
    let read: Vec<&str> = std::str::from_utf8(&printed.stdout)
        .unwrap()
        .split_terminator('\0')
        .collect();
    assert_eq!(read, words);
}

#[test]
fn writes_requests_as_greetd_reads_them() {
    assert_eq!(
        body(&Request::CreateSession { username: "me" }),
        r#"{"type":"create_session","username":"me"}"#
    );
    assert_eq!(
        body(&Request::PostAuthMessageResponse { response: None }),
        r#"{"type":"post_auth_message_response"}"#
    );
    assert_eq!(
        body(&Request::PostAuthMessageResponse {
            response: Some("pw")
        }),
        r#"{"type":"post_auth_message_response","response":"pw"}"#
    );
    let cmd = ["start".to_owned()];
    let env = ["A=b".to_owned()];
    assert_eq!(
        body(&Request::StartSession {
            cmd: &cmd,
            env: &env
        }),
        r#"{"type":"start_session","cmd":["start"],"env":["A=b"]}"#
    );
    assert_eq!(
        body(&Request::CancelSession),
        r#"{"type":"cancel_session"}"#
    );
}

#[test]
fn reads_replies() {
    let read = |text: &str| serde_json::from_str::<Reply>(text).unwrap();
    assert_eq!(read(r#"{"type":"success"}"#), Reply::Success);
    assert_eq!(
        read(r#"{"type":"auth_message","auth_message_type":"secret","auth_message":"Password: "}"#),
        Reply::AuthMessage {
            auth_message_type: "secret".to_owned(),
            auth_message: "Password: ".to_owned()
        }
    );
    assert_eq!(
        read(r#"{"type":"error","error_type":"auth_error","description":"no"}"#),
        Reply::Error {
            error_type: "auth_error".to_owned(),
            description: "no".to_owned()
        }
    );
}
