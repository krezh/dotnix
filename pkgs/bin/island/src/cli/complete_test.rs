use super::*;

fn next(line: &str) -> Vec<String> {
    let mut words: Vec<String> = line.split_whitespace().map(str::to_owned).collect();
    if line.ends_with(' ') || line.is_empty() {
        words.push(String::new());
    }
    match candidates(&words) {
        Answer::Words(words) => words.into_iter().map(|(word, _)| word).collect(),
        Answer::Files => vec!["<files>".to_owned()],
    }
}

#[test]
fn a_panel_s_views_complete_after_it_even_when_it_shares_a_command_s_name() {
    assert_eq!(next("ctl toggle ai "), ["chat", "usage"]);
    assert_eq!(next("ctl open ai c"), ["chat"]);
    assert!(next("ctl toggle media ").is_empty());
    assert!(next("ctl toggle ").contains(&"launcher".to_owned()));
}

#[test]
fn each_level_offers_what_can_go_there() {
    assert_eq!(next("ctl tog"), ["toggle"]);
    assert_eq!(next("ctl volume "), ["up", "down", "set", "mute"]);
    assert!(next("ctl volume up ").is_empty());
    assert_eq!(next("ctl --json dn"), ["dnd"]);
    assert_eq!(next("completions "), ["bash", "fish", "zsh"]);
}

#[test]
fn options_and_their_values_complete() {
    assert_eq!(
        next("logs --level "),
        ["error", "warn", "info", "debug", "trace"]
    );
    assert!(next("logs -n 20 --").contains(&"--no-follow".to_owned()));
    assert!(next("logs --module ").contains(&"audio".to_owned()));
    assert_eq!(next("--config "), ["<files>"]);
    assert!(next("--opacity 0.9 ").contains(&"ctl".to_owned()));
}

#[test]
fn what_to_log_completes_with_its_level() {
    let first = next("logs ");
    for word in ["level", "audio", "debug", "--since"] {
        assert!(first.contains(&word.to_owned()), "{word}");
    }
    assert_eq!(next("logs audio=d"), ["audio=debug"]);
    assert_eq!(
        next("logs tray audio=error,media=t"),
        ["audio=error,media=trace"]
    );
    assert!(next("logs audio").contains(&"audio=debug".to_owned()));
    assert!(!next("logs audio ").contains(&"level".to_owned()));
    assert!(next("logs --errors au").contains(&"audio".to_owned()));
    assert_eq!(next("logs --since y"), ["yesterday"]);
    assert_eq!(next("logs --level=de"), ["--level=debug"]);
    assert!(next("logs --since 1h med").contains(&"media".to_owned()));
}

#[test]
fn changing_what_is_logged_completes_too() {
    assert_eq!(next("logs level res"), ["reset", "resume"]);
    assert_eq!(next("logs level audio=o"), ["audio=off"]);
    assert!(!next("logs level audio=debug ").contains(&"reset".to_owned()));
    assert!(next("logs level --").is_empty());
    assert!(!next("logs level ").contains(&"--since".to_owned()));
    assert!(next("logs level --level=de").is_empty());
    assert!(next("logs level reset ").is_empty());
    assert!(next("logs level reset --").is_empty());
}

#[test]
fn what_other_programs_run_is_not_offered() {
    let top = next("");
    assert!(top.contains(&"ctl".to_owned()) && top.contains(&"logs".to_owned()));
    assert!(!top.contains(&"ai-hook".to_owned()));
}
