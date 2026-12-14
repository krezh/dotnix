//! Which of the installed faces text in many weights can do without.

use cosmic_text::{Stretch, Style, fontdb};

use crate::theme::FONT;

/// The weights a family is kept in, or the nearest it has.
const WEIGHTS: [u16; 2] = [400, 600];

/// The faces that only repeat what another of their family can write.
pub fn spare(faces: &fontdb::Database) -> Vec<fontdb::ID> {
    let mut families: std::collections::HashMap<&str, Vec<&fontdb::FaceInfo>> =
        std::collections::HashMap::new();
    for face in faces.faces() {
        let family = face.families.first().map_or("", |(name, _)| name.as_str());
        if family != FONT {
            families.entry(family).or_default().push(face);
        }
    }
    let far = |face: &fontdb::FaceInfo, weight: u16| {
        (
            face.style != Style::Normal,
            face.stretch != Stretch::Normal,
            face.weight.0.abs_diff(weight),
        )
    };
    families
        .into_values()
        .flat_map(|family| {
            let kept = WEIGHTS.map(|weight| {
                family
                    .iter()
                    .min_by_key(|face| far(face, weight))
                    .map(|face| face.id)
            });
            family
                .into_iter()
                .map(|face| face.id)
                .filter(move |id| !kept.contains(&Some(*id)))
        })
        .collect()
}

#[cfg(test)]
#[path = "faces_test.rs"]
mod tests;
