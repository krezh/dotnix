use super::{Question, names, step};
use crate::features::ai::view::Picks;

fn question(header: &str) -> Question {
    Question {
        header: header.to_owned(),
        text: format!("{header}?"),
        multi: false,
        options: vec![
            ("a".to_owned(), String::new()),
            ("b".to_owned(), String::new()),
        ],
    }
}

#[test]
fn tabs_go_by_number_in_a_pop_up_once_their_names_are_too_long_together() {
    let short = [question("Where to"), question("What")];
    assert_eq!(names(&short, 0, true), ["Where to", "What"]);
    let long = [
        question("Auth method"),
        question("Libraries"),
        question("Approach"),
        question("Naming"),
    ];
    assert_eq!(names(&long, 1, true), ["1", "Libraries", "3", "4"]);
    assert_eq!(
        names(&long, 1, false),
        ["Auth method", "Libraries", "Approach", "Naming"]
    );
    assert_eq!(names(&[question("")], 0, false), ["1"]);
}

#[test]
fn the_step_never_passes_the_last_question() {
    let questions = [question("One"), question("Two")];
    let mut picks = Picks::default();
    picks.step = 5;
    assert_eq!(step(&picks, &questions), 1);
}
