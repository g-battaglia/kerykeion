//! Direct typed projection of canonical subject fields and rulership tables.
use super::{ChartPoint, DominantScore, Sign, Subject};

pub(crate) const HOUSES: [&str; 12] = [
    "first_house",
    "second_house",
    "third_house",
    "fourth_house",
    "fifth_house",
    "sixth_house",
    "seventh_house",
    "eighth_house",
    "ninth_house",
    "tenth_house",
    "eleventh_house",
    "twelfth_house",
];
const PLANETS: [&str; 10] = [
    "sun", "moon", "mercury", "venus", "mars", "jupiter", "saturn", "uranus", "neptune", "pluto",
];

/// Borrow one canonical point; absent optional points remain absent.
pub(crate) fn subject_point<'a, M>(subject: &'a Subject<M>, name: &str) -> Option<&'a ChartPoint> {
    match name {
        "sun" => subject.sun.as_ref(),
        "moon" => subject.moon.as_ref(),
        "mercury" => subject.mercury.as_ref(),
        "venus" => subject.venus.as_ref(),
        "mars" => subject.mars.as_ref(),
        "jupiter" => subject.jupiter.as_ref(),
        "saturn" => subject.saturn.as_ref(),
        "uranus" => subject.uranus.as_ref(),
        "neptune" => subject.neptune.as_ref(),
        "pluto" => subject.pluto.as_ref(),
        "ascendant" => subject.ascendant.as_ref(),
        "medium_coeli" => subject.medium_coeli.as_ref(),
        "descendant" => subject.descendant.as_ref(),
        "imum_coeli" => subject.imum_coeli.as_ref(),
        "first_house" => Some(&subject.first_house),
        "second_house" => Some(&subject.second_house),
        "third_house" => Some(&subject.third_house),
        "fourth_house" => Some(&subject.fourth_house),
        "fifth_house" => Some(&subject.fifth_house),
        "sixth_house" => Some(&subject.sixth_house),
        "seventh_house" => Some(&subject.seventh_house),
        "eighth_house" => Some(&subject.eighth_house),
        "ninth_house" => Some(&subject.ninth_house),
        "tenth_house" => Some(&subject.tenth_house),
        "eleventh_house" => Some(&subject.eleventh_house),
        "twelfth_house" => Some(&subject.twelfth_house),
        _ => None,
    }
}

pub(super) fn angle_degrees(subject: &Subject) -> [Option<f64>; 4] {
    [
        subject.ascendant.as_ref(),
        subject.medium_coeli.as_ref(),
        subject.descendant.as_ref(),
        subject.imum_coeli.as_ref(),
    ]
    .map(|p| p.map(|p| p.abs_pos))
}
pub(super) fn scoring_planets(subject: &Subject) -> Vec<&ChartPoint> {
    PLANETS
        .iter()
        .filter_map(|name| subject_point(subject, name))
        .collect()
}
pub(super) fn house_cusps(subject: &Subject) -> [f64; 12] {
    [
        &subject.first_house,
        &subject.second_house,
        &subject.third_house,
        &subject.fourth_house,
        &subject.fifth_house,
        &subject.sixth_house,
        &subject.seventh_house,
        &subject.eighth_house,
        &subject.ninth_house,
        &subject.tenth_house,
        &subject.eleventh_house,
        &subject.twelfth_house,
    ]
    .map(|p| p.abs_pos)
}
pub(super) fn sign_ruler(sign: Sign) -> &'static [&'static str] {
    super::modern_ruler_data(sign)
}
pub(super) fn rulers_inverse() -> Vec<(&'static str, Vec<Sign>)> {
    let mut result: Vec<(&str, Vec<Sign>)> = Vec::new();
    for sign in Sign::ORDERED {
        for ruler in super::modern_ruler_data(sign) {
            if let Some((_, signs)) = result.iter_mut().find(|(name, _)| name == ruler) {
                signs.push(sign);
            } else {
                result.push((ruler, vec![sign]));
            }
        }
    }
    result
}
pub(super) fn category_winner(items: &[DominantScore]) -> Option<String> {
    items
        .iter()
        .find(|item| item.is_dominant)
        .or_else(|| items.first())
        .map(|item| item.name.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reuse an owned subject input and mutate only synthetic reader values.
    fn subject() -> Subject {
        serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/validation/references/reference-aspects/first_subject.json"
        )))
        .expect("owned subject input")
    }

    #[test]
    fn native_readers_keep_point_borrows_and_raw_cusp_values() {
        let mut original = subject();
        original.sun = None;
        original.ascendant = None;
        original.first_house.abs_pos = 360.0;
        original.twelfth_house.abs_pos = -0.0;
        let points = super::super::scoring_planets(&original);
        assert!(std::ptr::eq(points[0], original.moon.as_ref().unwrap()));
        assert_eq!(super::super::angle_degrees(&original)[0], None);
        let cusps = super::super::house_cusps(&original);
        assert_eq!(cusps[0].to_bits(), 360.0_f64.to_bits());
        assert_eq!(cusps[11].to_bits(), (-0.0_f64).to_bits());
    }

    #[test]
    fn native_rulership_lookup_and_inverse_keep_existing_data_order() {
        assert_eq!(super::super::modern_rulers(Sign::Ari), ["Mars"]);
        let inverse = super::super::rulers_inverse();
        assert_eq!(inverse[0], ("Mars", vec![Sign::Ari]));
        assert_eq!(inverse[1], ("Venus", vec![Sign::Tau, Sign::Lib]));
        assert_eq!(inverse[2], ("Mercury", vec![Sign::Gem, Sign::Vir]));
        assert_eq!(inverse.len(), 10);
    }
}
