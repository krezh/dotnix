use super::*;

fn settings(text: &str) -> Settings {
    toml::from_str(text).unwrap()
}

fn row(country: &str, added: bool) -> Row {
    Row {
        country: country.to_owned(),
        added,
        ..Row::default()
    }
}

#[test]
fn what_the_config_leaves_out_is_what_was_picked() {
    let config = settings("[[countries]]\ncountry = \"DE\"\nregion = \"BY\"");
    let picked = Row {
        region: Some("BE".to_owned()),
        categories: Some(vec!["school".to_owned(), "gone".to_owned()]),
        color: Some("red".to_owned()),
        ..row("DE", false)
    };
    let found = countries(&config, true, &[picked]);
    assert_eq!(found[0].region.value, "BY");
    assert!(found[0].region.fixed);
    assert_eq!(found[0].categories.value, ["school"]);
    assert!(!found[0].categories.fixed);
    assert_eq!(found[0].color.value, "red");
    assert!(!found[0].color.fixed);
}

#[test]
fn the_config_comes_first_and_added_ones_need_leave() {
    let config = settings("[[countries]]\ncountry = \"se\"");
    let rows = [row("NO", true), row("SE", true), row("FI", false)];
    let codes = |allow| -> Vec<String> {
        countries(&config, allow, &rows)
            .into_iter()
            .map(|each| each.code)
            .collect()
    };
    assert_eq!(codes(true), ["SE", "NO"]);
    assert_eq!(codes(false), ["SE"]);
}

#[test]
fn a_new_country_starts_with_its_days_off() {
    let sweden = country(data::known("SE").unwrap(), 0, None, None);
    let mut categories = sweden.categories.value;
    categories.sort();
    assert_eq!(categories, ["de_facto", "public"]);
    assert_eq!(sweden.color.value, "peach");
}

#[test]
fn what_the_config_sets_cannot_be_asked_away() {
    let config =
        settings("[[countries]]\ncountry = \"SE\"\ncolor = \"red\"\ncategories = [\"public\"]");
    let mut holidays = Holidays {
        on: Setting {
            value: true,
            fixed: true,
        },
        countries: countries(&config, true, &[]),
        ..Holidays::default()
    };
    let before = holidays.clone();
    for each in [
        Ask::Show(false),
        Ask::Remove("SE".to_owned()),
        Ask::Color("SE".to_owned(), "blue"),
        Ask::Category("SE".to_owned(), "bank".to_owned(), true),
    ] {
        ask(&mut holidays, each);
    }
    assert_eq!(holidays, before);
}
