use super::*;

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Settings {
    #[serde(deserialize_with = "within::<1, 3, _, _>")]
    between: Option<u32>,
    #[serde(deserialize_with = "at_least::<0, _, _>")]
    least: f32,
    #[serde(deserialize_with = "above::<0, _, _>")]
    over: f64,
    #[serde(deserialize_with = "filled")]
    words: Vec<String>,
    #[serde(deserialize_with = "program")]
    command: Vec<String>,
    #[serde(deserialize_with = "distinct")]
    once: Vec<u32>,
}

fn read(raw: &str) -> Result<Settings, String> {
    toml::from_str(raw).map_err(|error| error.to_string())
}

#[test]
fn the_ends_are_allowed() {
    assert_eq!(read("between = 1").unwrap().between, Some(1));
    assert_eq!(read("between = 3").unwrap().between, Some(3));
    assert_eq!(read("least = 0").unwrap().least, 0.0);
    assert!(read("over = 0").is_err());
    assert_eq!(read("over = 0.1").unwrap().over, 0.1);
}

#[test]
fn what_is_left_out_is_not_checked() {
    assert_eq!(read("").unwrap().between, None);
}

#[test]
fn nan_is_never_allowed() {
    assert!(read("least = nan").is_err());
    assert!(read("over = nan").is_err());
}

#[test]
fn a_list_can_be_empty_but_nothing_in_it() {
    assert!(read("words = []").unwrap().words.is_empty());
    assert_eq!(read("words = ['a']").unwrap().words, ["a"]);
    assert!(read("words = ['a', ' ']").is_err());
}

#[test]
fn a_command_starts_with_a_program() {
    assert_eq!(
        read("command = ['foot', '']").unwrap().command,
        ["foot", ""]
    );
    assert!(read("command = []").is_err());
    assert!(read("command = [' ', '-e']").is_err());
}

#[test]
fn nothing_is_listed_twice() {
    assert_eq!(read("once = [1, 2]").unwrap().once, [1, 2]);
    assert!(read("once = [1, 2, 1]").is_err());
}

#[test]
fn a_mistake_names_the_setting_and_its_limits() {
    let error = read("between = 4").unwrap_err();
    assert!(error.contains("between"), "{error}");
    assert!(error.contains("must be from 1 to 3"), "{error}");
}
