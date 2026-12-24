use super::{
    super::state::tests::{country, date},
    *,
};

#[test]
fn the_first_country_leads_and_others_follow() {
    let mut holidays = Holidays {
        countries: vec![
            country("SE", "", &["public", "de_facto"]),
            country("DE", "BY", &["public"]),
        ],
        ..Holidays::default()
    };
    let christmas = words(&holidays, date(2026, 12, 25)).unwrap();
    assert_eq!(christmas.name, "Juldagen");
    assert_eq!(christmas.kind, "Public");
    assert_eq!(christmas.rest, "Germany (public): Erster Weihnachtstag");
    assert_eq!(christmas.color, holidays.countries[0].tint());
    let unity = words(&holidays, date(2026, 10, 3)).unwrap();
    assert_eq!(unity.rest, "Germany");
    assert_eq!(words(&holidays, date(2026, 12, 9)), None);
    holidays.on.value = false;
    assert_eq!(words(&holidays, date(2026, 12, 25)), None);
}

#[test]
fn a_day_not_off_is_gray() {
    let holidays = Holidays {
        countries: vec![country("SE", "", &["optional"])],
        ..Holidays::default()
    };
    assert_eq!(words(&holidays, date(2027, 1, 5)).unwrap().color, SUBTEXT0);
}
