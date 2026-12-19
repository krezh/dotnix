#![forbid(unsafe_code)]

use std::{path::Path, process::Stdio};

use rustix::process::{Pid, getsid};

use super::{Launch, detached_command, parse_exec, web_link};

#[test]
fn direct_launch_starts_a_session_not_just_a_process_group() {
    let launch = Launch {
        id: "session-test".into(),
        name: "session-test".into(),
        argv: vec!["cat".into()],
        directory: Some("/".into()),
    };
    // Keep the child alive until wait closes its input.
    let mut child = detached_command(&launch, Path::new("cat"))
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let pid = Pid::from_child(&child);
    let session = getsid(Some(pid));
    assert!(child.wait().unwrap().success());
    assert_eq!(session, Ok(pid));
}

#[test]
fn opens_only_web_links() {
    assert!(web_link("https://meet.google.com/abc-defg-hij"));
    assert!(web_link("HTTP://example.com"));
    assert!(!web_link("file:///home/me/evil.desktop"));
    assert!(!web_link("steam://run/1"));
    assert!(!web_link("javascript:alert(1)"));
    assert!(!web_link("https://"));
    assert!(!web_link("https://example.com/\nfile:///etc"));
    assert!(!web_link("-https://x"));
}

#[test]
fn splits_plain_words_and_drops_field_codes() {
    assert_eq!(
        parse_exec("firefox %U", "Firefox"),
        Some(vec!["firefox".to_owned()])
    );
    assert_eq!(
        parse_exec("code --new-window %F", "Code"),
        Some(vec!["code".to_owned(), "--new-window".to_owned()])
    );
}

#[test]
fn keeps_quoted_arguments_together() {
    assert_eq!(
        parse_exec(r#"sh -c "echo \"hi there\" > \$HOME/x""#, "Sh"),
        Some(vec![
            "sh".to_owned(),
            "-c".to_owned(),
            r#"echo "hi there" > $HOME/x"#.to_owned()
        ])
    );
}

#[test]
fn expands_percent_and_app_name() {
    assert_eq!(
        parse_exec("app --rate 100%% --title %c", "My App"),
        Some(vec![
            "app".to_owned(),
            "--rate".to_owned(),
            "100%".to_owned(),
            "--title".to_owned(),
            "My App".to_owned()
        ])
    );
}

#[test]
fn rejects_unterminated_quotes_and_empty_lines() {
    assert_eq!(parse_exec(r#"app "broken"#, "App"), None);
    assert_eq!(parse_exec("  %U ", "App"), None);
}
