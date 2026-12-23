use super::*;

pub fn date(year: i32, month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day).unwrap()
}

pub fn country(code: &str, region: &str, categories: &[&str]) -> Country {
    Country {
        code: code.to_owned(),
        name: data::known(code).unwrap().name.clone(),
        config: false,
        region: Setting {
            value: region.to_owned(),
            fixed: false,
        },
        categories: Setting {
            value: categories.iter().map(|&each| each.to_owned()).collect(),
            fixed: false,
        },
        color: Setting {
            value: "peach",
            fixed: false,
        },
        days: Arc::new(data::read(code).unwrap()),
        error: None,
    }
}

#[test]
fn only_the_first_country_colors_days() {
    let mut holidays = Holidays {
        countries: vec![
            country("SE", "", &["public", "de_facto"]),
            country("DE", "BY", &["public"]),
        ],
        ..Holidays::default()
    };
    assert!(holidays.day_off(date(2026, 12, 24)).is_some());
    // German Unity Day.
    assert_eq!(holidays.day_off(date(2026, 10, 3)), None);
    holidays.countries.swap(0, 1);
    assert!(holidays.day_off(date(2026, 10, 3)).is_some());
    assert_eq!(holidays.day_off(date(2026, 12, 24)), None);
    holidays.on.value = false;
    assert_eq!(holidays.day_off(date(2026, 10, 3)), None);
}

#[test]
fn the_date_is_colored_on_a_day_off_unless_turned_off() {
    let mut holidays = Holidays {
        countries: vec![country("SE", "", &["public", "de_facto"])],
        ..Holidays::default()
    };
    let eve = date(2026, 12, 24);
    assert_eq!(holidays.date_tint(eve), holidays.day_off(eve));
    assert!(holidays.date_tint(eve).is_some());
    assert_eq!(holidays.date_tint(date(2026, 12, 23)), None);
    holidays.color_date.value = false;
    assert_eq!(holidays.date_tint(eve), None);
    assert!(holidays.day_off(eve).is_some());
}

#[test]
fn only_days_off_are_colored() {
    let sweden = country("SE", "", &["public", "de_facto", "optional"]);
    let twelfth = date(2027, 1, 5);
    assert_eq!(sweden.names(twelfth, Language::English).len(), 1);
    assert!(!sweden.is_free_on(twelfth));
}

#[test]
fn a_region_has_its_own() {
    let saints = date(2027, 11, 1);
    assert!(country("DE", "BY", &["public"]).is_free_on(saints));
    assert!(!country("DE", "BE", &["public"]).is_free_on(saints));
    assert!(!country("DE", "", &["public"]).is_free_on(saints));
}

#[test]
fn a_name_in_two_categories_shows_once() {
    let sweden = country("SE", "", &["public", "de_facto", "bank"]);
    let eve = date(2026, 12, 24);
    assert_eq!(sweden.names(eve, Language::Native), ["Julafton"]);
    assert_eq!(sweden.names(eve, Language::English), ["Christmas Eve"]);
    assert_eq!(sweden.next(date(2026, 12, 24)), Some(eve));
}

#[test]
fn a_kind_giving_the_day_off_hides_the_rest() {
    let sweden = country("SE", "", &["public", "de_facto", "optional", "bank"]);
    assert_eq!(sweden.kinds(date(2026, 12, 25)), "Public");
    assert_eq!(sweden.kinds(date(2026, 12, 24)), "De facto");
    assert_eq!(sweden.kinds(date(2027, 1, 5)), "Bank, Optional");
    assert_eq!(sweden.kinds(date(2026, 12, 9)), "");
}

#[test]
fn categories_read_as_words() {
    assert_eq!(category_name("de_facto"), "De facto");
}
