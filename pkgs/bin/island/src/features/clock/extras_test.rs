use super::*;
use crate::features::clock::testing::event;

#[test]
fn reads_categories() {
    let event = event("CATEGORIES:Work,Plans\\, big\nCATEGORIES:Work,Travel");
    assert_eq!(categories(&event), ["Work", "Plans, big", "Travel"]);
}

#[test]
fn reads_files() {
    let event = event(
        "ATTACH;FILENAME=Agenda.pdf:https://files.example.com/d/1?x=2
ATTACH:https://files.example.com/plans/notes.txt#top
ATTACH;ENCODING=BASE64;VALUE=BINARY:aGk=
ATTACH:cid:part1@example.com",
    );
    let files = files(&event);
    let names: Vec<&str> = files.iter().map(|file| file.name.as_str()).collect();
    assert_eq!(names, ["Agenda.pdf", "notes.txt"]);
    assert_eq!(files[0].link, "https://files.example.com/d/1?x=2");
}

#[test]
fn picks_the_nearest_color() {
    assert!(css_colors::COLORS.is_sorted_by(|a, b| a.0 < b.0));
    let of = |name: &str| color(&event(&format!("COLOR:{name}")));
    assert_eq!(of("teal"), Some("teal"));
    assert_eq!(of("DarkOrange"), Some("peach"));
    assert_eq!(of("orange"), Some("peach"));
    assert_eq!(of("gold"), Some("yellow"));
    assert_eq!(of("navy"), Some("blue"));
    assert_eq!(of("red"), Some("maroon"));
    assert_eq!(of("rebeccapurple"), Some("mauve"));
    assert_eq!(of("gray"), None);
    assert_eq!(of("nonsense"), None);
}
