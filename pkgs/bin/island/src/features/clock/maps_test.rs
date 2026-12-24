use super::*;

const POINT: Point = Point {
    latitude: 59_337_600,
    longitude: -500_050,
};

#[test]
fn a_point_wins_over_its_words() {
    assert_eq!(
        Maps::OpenStreetMap
            .link(Some(POINT), Some("Studio"))
            .unwrap(),
        "https://www.openstreetmap.org/?mlat=59.337600&mlon=-0.500050#map=17/59.337600/-0.500050"
    );
    assert_eq!(
        Maps::Google.link(Some(POINT), None).unwrap(),
        "https://www.google.com/maps/search/?api=1&query=59.337600%2C-0.500050"
    );
}

#[test]
fn words_are_searched_for_encoded() {
    let words = Some("Room 3, Main St & 5th Ave");
    assert_eq!(
        Maps::OpenStreetMap.link(None, words).unwrap(),
        "https://www.openstreetmap.org/search?query=Room%203%2C%20Main%20St%20%26%205th%20Ave"
    );
    assert_eq!(
        Maps::Google.link(None, words).unwrap(),
        "https://www.google.com/maps/search/?api=1&query=Room%203%2C%20Main%20St%20%26%205th%20Ave"
    );
    assert_eq!(Maps::Google.link(None, None), None);
}

#[test]
fn every_name_is_known() {
    assert!(NAMES.iter().all(|name| Maps::named(name).is_some()));
    assert_eq!(Maps::named("bing"), None);
}
