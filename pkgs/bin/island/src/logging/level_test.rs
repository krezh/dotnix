use super::*;
use crate::cli::render;

fn asked(line: &str) -> Result<Ask, String> {
    let words: Vec<String> = line.split_whitespace().map(str::to_owned).collect();
    parse(&words).map_err(|mistake| render(&mistake.lines(), false))
}

#[test]
fn a_level_is_shown_set_or_put_back() {
    assert!(matches!(asked(""), Ok(Ask::Levels)));
    assert!(matches!(asked("reset"), Ok(Ask::Reset)));
    let Ok(Ask::Set(spec)) = asked("audio=debug tray=off,warn") else {
        panic!("not set");
    };
    assert_eq!(spec, "audio=debug,tray=off,warn");
}

#[test]
fn mistakes_say_what_is_missing() {
    let text = asked("audio").unwrap_err();
    assert!(
        text.contains("audio needs a level, such as audio=debug"),
        "{text}"
    );
    let text = asked("audio=debgu").unwrap_err();
    assert!(text.contains("Did you mean debug?"), "{text}");
    assert!(parse(&[String::new()]).is_err());
    let text = asked(",").unwrap_err();
    assert!(text.contains("island logs level needs a level"), "{text}");
}

#[test]
fn hyphenated_feature_names_set_their_level() {
    for line in ["which-key=debug", "which_key=debug"] {
        assert!(matches!(asked(line), Ok(Ask::Set(_))), "{line}");
    }
}

#[test]
fn a_changed_level_names_the_usual_one() {
    let levels = Levels {
        now: "audio=debug".to_owned(),
        usual: "info".to_owned(),
        home: Home::Config,
    };
    let text = render(&lines(&Ask::Levels, &levels), false);
    assert!(
        text.contains("Logging audio=debug until island restarts"),
        "{text}"
    );
    assert!(text.contains("The config says info"), "{text}");
}
