use super::*;

#[test]
fn the_build_has_every_country_it_lists() {
    let index = index().expect("built with ISLAND_HOLIDAYS");
    assert!(index.len() > 200);
    for known in index {
        assert!(!known.categories.iter().any(|each| each == "workday"));
        let days = read(&known.code).unwrap();
        assert!(days.is_sorted_by_key(|day| day.on), "{}", known.code);
        assert!(
            days.iter()
                .all(|day| known.categories.contains(&day.category)),
            "{}",
            known.code
        );
    }
}

#[test]
fn sweden_has_its_eves() {
    let eve = NaiveDate::from_ymd_opt(2026, 12, 24).unwrap();
    let days = read("SE").unwrap();
    let found = days
        .iter()
        .find(|day| day.on == eve && day.category == "de_facto")
        .unwrap();
    assert_eq!(found.name, "Julafton");
    assert_eq!(found.english.as_deref(), Some("Christmas Eve"));
}

#[test]
fn a_search_puts_the_likeliest_first() {
    let codes = |query, taken: &[&str]| -> Vec<&str> {
        matches(query, taken)
            .into_iter()
            .map(|known| known.code.as_str())
            .collect()
    };
    assert_eq!(codes("se", &[])[0], "SE");
    assert_eq!(codes("Germ", &[])[0], "DE");
    assert!(!codes("sweden", &["SE"]).contains(&"SE"));
    assert!(codes("  ", &[]).is_empty());
    assert!(codes("a", &[]).len() <= MOST);
}
