use std::sync::Arc;

use super::*;

fn face(database: &mut fontdb::Database, family: &str, weight: u16, style: Style) -> fontdb::ID {
    database.push_face_info(fontdb::FaceInfo {
        id: fontdb::ID::dummy(),
        source: fontdb::Source::Binary(Arc::new(Vec::<u8>::new())),
        index: 0,
        families: vec![(family.to_owned(), fontdb::Language::English_UnitedStates)],
        post_script_name: family.to_owned(),
        style,
        weight: fontdb::Weight(weight),
        stretch: Stretch::Normal,
        monospaced: false,
    })
}

#[test]
fn a_family_keeps_its_upright_faces_nearest_the_weights_wanted() {
    let mut faces = fontdb::Database::new();
    let thin = face(&mut faces, "Other", 100, Style::Normal);
    face(&mut faces, "Other", 400, Style::Normal);
    let slanted = face(&mut faces, "Other", 400, Style::Italic);
    face(&mut faces, "Other", 700, Style::Normal);
    let mut gone = spare(&faces);
    gone.sort();
    assert_eq!(gone, [thin, slanted]);
}

#[test]
fn a_family_of_one_and_islands_own_are_left_alone() {
    let mut faces = fontdb::Database::new();
    face(&mut faces, "Only", 900, Style::Italic);
    face(&mut faces, FONT, 300, Style::Normal);
    face(&mut faces, FONT, 400, Style::Normal);
    face(&mut faces, FONT, 700, Style::Italic);
    assert!(spare(&faces).is_empty());
}
