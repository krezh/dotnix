use super::*;
use crate::features::clock::testing::event;

const STOCKHOLM: Point = Point {
    latitude: 59_329_300,
    longitude: 18_068_600,
};

#[test]
fn reads_coordinates() {
    let place = of(&event("GEO:59.3293;18.0686")).unwrap();
    assert_eq!(place.point, Some(STOCKHOLM));
    assert_eq!(place.words(), None);
    assert_eq!(of(&event("GEO:91;18")), None);
    assert_eq!(of(&event("GEO:here")), None);
}

#[test]
fn reads_apples_places() {
    let place = of(&event(
        r#"X-APPLE-STRUCTURED-LOCATION;VALUE=URI;X-ADDRESS="Main St 1\nTown, Sweden";X-APPLE-RADIUS=70;X-TITLE="Café: Nord":geo:59.3293,18.0686"#,
    ))
    .unwrap();
    assert_eq!(place.name.as_deref(), Some("Café: Nord"));
    assert_eq!(place.address.as_deref(), Some("Main St 1, Town, Sweden"));
    assert_eq!(place.point, Some(STOCKHOLM));
    assert_eq!(
        place.words().as_deref(),
        Some("Café: Nord, Main St 1, Town, Sweden")
    );
}

#[test]
fn reads_location_blocks() {
    let place = of(&event(
        "BEGIN:VLOCATION
UID:venue
NAME:Hall\\, main
GEO:59.3293;18.0686
END:VLOCATION",
    ))
    .unwrap();
    assert_eq!(place.name.as_deref(), Some("Hall, main"));
    assert_eq!(place.point, Some(STOCKHOLM));
}
