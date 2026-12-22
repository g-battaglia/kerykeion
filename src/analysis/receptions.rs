//! Mutual receptions among the seven classical planets.
//!
//! Source at the pinned source: `kerykeion.receptions.factory`
//! (`MutualReceptionsFactory`, `CLASSICAL_PLANET_FIELDS`) together with the
//! models `MutualReceptionModel` / `MutualReceptionsModel` in
//! `kerykeion.schemas.models` and the rulership lookups
//! [`crate::analysis::dignities::get_domicile_ruler`] /
//! [`crate::analysis::dignities::get_exaltation_ruler`].
//!
//! Two planets are in mutual reception when each occupies a sign of the
//! other's dignity:
//!
//! - **domicile**: each planet sits in a sign the other rules
//!   (e.g. Sun in Cancer — ruled by the Moon — while the Moon is in Leo —
//!   ruled by the Sun);
//! - **exaltation**: each planet sits in the sign of the other's exaltation
//!   (e.g. Sun in Libra — Saturn's exaltation — while Saturn is in Aries —
//!   the Sun's exaltation).
//!
//! Only the seven classical planets participate (Sun, Moon, Mercury, Venus,
//! Mars, Jupiter, Saturn): no nodes, no outer planets. The factory reads the
//! `.name` and `.sign` of each present classical point, in the fixed source
//! order sun → moon → mercury → venus → mars → jupiter → saturn, and emits at
//! most one entry per unordered pair per reception type (domicile and
//! exaltation listed separately). Planets absent from the subject are skipped.
//! Like the source, this is a terrestrial dignity technique: a chart whose
//! perspective is not Earth-centered (heliocentric, barycentric,
//! planetocentric, ...) is refused with
//! [`KerykeionError::InvalidConfiguration`]
//! rather than mixing frames into plausible but invalid output.
//!
//! JSON field names match the Python models exactly (`first_planet`,
//! `second_planet`, `reception_type`, `receptions`).

use serde::{Deserialize, Serialize};

use crate::foundation::error::KerykeionError;
use crate::foundation::models::{ChartPoint, Subject};

/// Classical planet fields in the source pair-iteration order.
///
/// Mirrors `CLASSICAL_PLANET_FIELDS` in `kerykeion.receptions.factory`:
/// sun, moon, mercury, venus, mars, jupiter, saturn. Used for documentation
/// and iteration; see [`classical_planets`] for the accessor over a subject.
pub const CLASSICAL_PLANET_FIELDS: [&str; 7] = [
    "sun", "moon", "mercury", "venus", "mars", "jupiter", "saturn",
];

/// How the two planets receive each other.
///
/// Source spelling is lowercase (`"domicile"`, `"exaltation"`), matching the
/// `reception_type` literal of `MutualReceptionModel`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReceptionType {
    /// Each planet sits in a sign the other rules.
    Domicile,
    /// Each planet sits in the sign of the other's exaltation.
    Exaltation,
}

impl ReceptionType {
    /// Source spelling (`"domicile"` / `"exaltation"`).
    pub fn as_str(self) -> &'static str {
        match self {
            ReceptionType::Domicile => "domicile",
            ReceptionType::Exaltation => "exaltation",
        }
    }

    /// Parse a source spelling; anything else is
    /// [`KerykeionError::UnknownValue`].
    pub fn parse(value: &str) -> Result<Self, KerykeionError> {
        match value {
            "domicile" => Ok(ReceptionType::Domicile),
            "exaltation" => Ok(ReceptionType::Exaltation),
            _ => Err(KerykeionError::UnknownValue {
                setting: "reception_type",
                value: value.to_owned(),
            }),
        }
    }
}

impl std::fmt::Display for ReceptionType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One mutual reception between two classical planets.
///
/// Mirrors `MutualReceptionModel`. Calculated entries put the earlier planet
/// in the fixed classical order first and the later one second.
/// Stored input requires each exact classical label through the existing
/// dignity-holder reader. It does not reorder a pair or recalculate reception.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MutualReception {
    /// One planet of the pair (classical-order first).
    #[serde(deserialize_with = "crate::analysis::dignities::deserialize_classical_planet")]
    pub first_planet: String,
    /// The other planet (classical-order second).
    #[serde(deserialize_with = "crate::analysis::dignities::deserialize_classical_planet")]
    pub second_planet: String,
    /// Whether the exchange is by domicile or by exaltation.
    pub reception_type: ReceptionType,
}

/// All mutual receptions of a chart.
///
/// Mirrors `MutualReceptionsModel`: one entry per deduplicated pair, domicile
/// and exaltation receptions listed separately.
/// Stored lists retain their supplied order and duplicates; deserialization
/// validates labels without imposing the factory's pair-generation policy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MutualReceptions {
    /// The detected receptions, in pair-iteration order.
    ///
    /// The pin gives this ring a `default_factory=list`, so an omitted key
    /// reads empty.
    #[serde(default)]
    pub receptions: Vec<MutualReception>,
}

/// The classical planets present on a subject, in source pair order.
///
/// Returns references to the subject's sun, moon, mercury, venus, mars,
/// jupiter and saturn points, skipping planets absent from the subject
/// (not requested in `active_points` or not computed), exactly as the source
/// factory skips `None` fields.
pub fn classical_planets(subject: &Subject) -> Vec<&ChartPoint> {
    [
        subject.sun.as_ref(),
        subject.moon.as_ref(),
        subject.mercury.as_ref(),
        subject.venus.as_ref(),
        subject.mars.as_ref(),
        subject.jupiter.as_ref(),
        subject.saturn.as_ref(),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// Find every mutual reception among a chart's classical planets.
///
/// Mirrors `MutualReceptionsFactory::from_subject`: for each unordered pair
/// of present classical planets (fixed order, `i < j`), pushes a domicile
/// entry when each planet rules the sign the other occupies, and an
/// exaltation entry when each is exalted in the other's sign. Planet identity
/// is read from the point's `name`, as the source compares
/// `get_domicile_ruler(sign) == str(other.name)`.
///
/// # Errors
///
/// Returns
/// [`KerykeionError::InvalidConfiguration`]
/// when the chart's perspective is not terrestrial (only apparent/true
/// geocentric and topocentric charts share the angles' Earth frame), mirroring
/// the source `KerykeionException` raised via `has_terrestrial_frame`.
///
/// # Example
///
/// ```rust
/// use kerykeion_core::analysis::receptions::ReceptionType;
///
/// assert_eq!(ReceptionType::parse("domicile").unwrap(), ReceptionType::Domicile);
/// assert_eq!(ReceptionType::Domicile.as_str(), "domicile");
/// ```
pub struct MutualReceptionsFactory;

impl MutualReceptionsFactory {
    /// Collect receptions using an explicitly captured ordered field selection.
    /// The same terrestrial guard and dignity lookups as [`Self::from_subject`]
    /// apply; missing optional points are skipped and pair order is retained.
    pub fn with_settings<S: crate::analysis::horary::HoraryInput + ?Sized>(
        subject: &S,
        fields: &[String],
        terrestrial_perspectives: &[String],
    ) -> Result<MutualReceptions, KerykeionError> {
        crate::analysis::horary::significators::receptions_with_settings(
            subject,
            fields,
            terrestrial_perspectives,
        )
    }

    /// Collect domicile and exaltation mutual receptions.
    pub fn from_subject(subject: &Subject) -> Result<MutualReceptions, KerykeionError> {
        crate::analysis::horary::significators::receptions(subject)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::foundation::enums::{HouseName, Sign, ZodiacType};
    use crate::foundation::models::{ChartPoint, Subject};
    use crate::foundation::points::PointType;
    use crate::foundation::systems::{HouseSystem, Perspective};

    fn point(name: &str, sign: Sign) -> ChartPoint {
        ChartPoint {
            name: name.to_owned(),
            quality: sign.quality(),
            element: sign.element(),
            sign,
            sign_num: 0,
            position: 10.0,
            abs_pos: 10.0,
            emoji: String::new(),
            point_type: PointType::AstrologicalPoint,
            house: None,
            retrograde: Some(false),
            speed: Some(1.0),
            motion_state: None,
            declination: None,
            ecliptic_latitude: None,
            magnitude: None,
            source: None,
            precision_class: None,
            ephemeris_coverage_start_jd: None,
            ephemeris_coverage_end_jd: None,
            source_reviewed: None,
            gauquelin_sector: None,
            azimuth: None,
            altitude_above_horizon: None,
            is_out_of_bounds: None,
            decan_number: None,
            decan_ruler: None,
            term_ruler: None,
            essential_dignity: None,
            dignity_score: None,
            nakshatra: None,
            nakshatra_number: None,
            nakshatra_pada: None,
            nakshatra_lord: None,
            near_point: None,
            orb: None,
            aspect: None,
            longitude: None,
            latitude: None,
            degree: None,
        }
    }

    fn sign(code: &str) -> Sign {
        Sign::ORDERED
            .into_iter()
            .find(|s| s.code() == code)
            .expect("known sign code")
    }

    #[allow(clippy::too_many_lines)]
    fn subject_with(perspective: Perspective, planets: &[(usize, &str)]) -> Subject {
        let cusp = |i: u8| {
            let mut cusp = point(
                HouseName::from_number(i + 1).unwrap().as_str(),
                Sign::ORDERED[usize::from(i)],
            );
            cusp.point_type = PointType::House;
            cusp.position = 0.0;
            cusp
        };
        let mut planet_slots: [Option<ChartPoint>; 7] = [None, None, None, None, None, None, None];
        for (index, code) in planets {
            let names = [
                "Sun", "Moon", "Mercury", "Venus", "Mars", "Jupiter", "Saturn",
            ];
            planet_slots[*index] = Some(point(names[*index], sign(code)));
        }
        let [sun, moon, mercury, venus, mars, jupiter, saturn] = planet_slots;
        Subject {
            name: "Test".to_owned(),
            metadata: crate::foundation::models::DatedMetadata {
                city: "Test".to_owned(),
                nation: "XX".to_owned(),
                lng: 0.0,
                lat: 0.0,
                tz_str: "Etc/UTC".to_owned(),
                iso_formatted_local_datetime: "2000-01-01T00:00:00".to_owned(),
                iso_formatted_utc_datetime: "2000-01-01T00:00:00+00:00".to_owned(),
                julian_day: 2451544.5,
                day_of_week: "Saturday".to_owned(),
                year: 2000,
                month: 1,
                day: 1,
                hour: 0,
                minute: 0,
            },
            altitude: None,
            zodiac_type: ZodiacType::Tropical,
            sidereal_mode: None,
            houses_system_identifier: HouseSystem::Placidus,
            houses_system_name: "Placidus".to_owned(),
            perspective_type: perspective,
            ayanamsa_value: None,
            custom_ayanamsa_t0: None,
            custom_ayanamsa_ayan_t0: None,
            nakshatra_ayanamsa: None,
            nakshatra_ayanamsa_value: None,
            is_diurnal: Some(false),
            sun,
            moon,
            mercury,
            venus,
            mars,
            jupiter,
            saturn,
            uranus: None,
            neptune: None,
            pluto: None,
            ascendant: None,
            descendant: None,
            medium_coeli: None,
            imum_coeli: None,
            chiron: None,
            earth: None,
            pholus: None,
            mean_lilith: None,
            true_lilith: None,
            interpolated_lilith: None,
            mean_priapus: None,
            true_priapus: None,
            interpolated_perigee: None,
            white_moon: None,
            ceres: None,
            pallas: None,
            juno: None,
            vesta: None,
            eris: None,
            sedna: None,
            haumea: None,
            makemake: None,
            ixion: None,
            orcus: None,
            quaoar: None,
            cupido: None,
            hades: None,
            zeus: None,
            kronos: None,
            apollon: None,
            admetos: None,
            vulkanus: None,
            poseidon: None,
            fixed_stars: Vec::new(),
            active_midpoints: Vec::new(),
            pars_fortunae: None,
            pars_spiritus: None,
            pars_amoris: None,
            pars_fidei: None,
            vertex: None,
            anti_vertex: None,
            first_house: cusp(0),
            second_house: cusp(1),
            third_house: cusp(2),
            fourth_house: cusp(3),
            fifth_house: cusp(4),
            sixth_house: cusp(5),
            seventh_house: cusp(6),
            eighth_house: cusp(7),
            ninth_house: cusp(8),
            tenth_house: cusp(9),
            eleventh_house: cusp(10),
            twelfth_house: cusp(11),
            mean_north_lunar_node: None,
            true_north_lunar_node: None,
            mean_south_lunar_node: None,
            true_south_lunar_node: None,
            houses_names_list: HouseName::ORDERED.to_vec(),
            active_points: Vec::new(),
            ephemeris_warnings: Vec::new(),
            polar_house_fallbacks: Vec::new(),
            coincident_house_cusps: Vec::new(),
            lunar_phase: None,
            gauquelin_sector_cusps: None,
            nutation: None,
        }
    }

    #[test]
    fn domicile_reception_detected() {
        // Sun in Cancer (Moon's sign), Moon in Leo (Sun's sign).
        let subject = subject_with(Perspective::ApparentGeocentric, &[(0, "Can"), (1, "Leo")]);
        let out = MutualReceptionsFactory::from_subject(&subject).unwrap();
        assert_eq!(
            out.receptions
                .iter()
                .map(|r| (
                    r.first_planet.clone(),
                    r.second_planet.clone(),
                    r.reception_type
                ))
                .collect::<Vec<_>>(),
            vec![("Sun".to_owned(), "Moon".to_owned(), ReceptionType::Domicile)]
        );
    }

    #[test]
    fn exaltation_reception_detected() {
        // Sun in Libra (Saturn's exaltation), Saturn in Aries (Sun's exaltation).
        let subject = subject_with(Perspective::ApparentGeocentric, &[(0, "Lib"), (6, "Ari")]);
        let out = MutualReceptionsFactory::from_subject(&subject).unwrap();
        assert_eq!(
            out.receptions
                .iter()
                .map(|r| (
                    r.first_planet.clone(),
                    r.second_planet.clone(),
                    r.reception_type
                ))
                .collect::<Vec<_>>(),
            vec![(
                "Sun".to_owned(),
                "Saturn".to_owned(),
                ReceptionType::Exaltation
            )]
        );
    }

    #[test]
    fn one_sided_placement_is_no_reception() {
        // Sun in Cancer but Moon in Aries: the Moon is not in the Sun's sign.
        let subject = subject_with(Perspective::ApparentGeocentric, &[(0, "Can"), (1, "Ari")]);
        let out = MutualReceptionsFactory::from_subject(&subject).unwrap();
        assert!(out.receptions.is_empty());
    }

    #[test]
    fn absent_planets_are_skipped() {
        let subject = subject_with(Perspective::ApparentGeocentric, &[(0, "Can")]);
        let out = MutualReceptionsFactory::from_subject(&subject).unwrap();
        assert!(out.receptions.is_empty());
    }

    #[test]
    fn non_terrestrial_chart_is_refused() {
        let subject = subject_with(Perspective::Heliocentric, &[(2, "Vir"), (3, "Tau")]);
        let err = MutualReceptionsFactory::from_subject(&subject).unwrap_err();
        assert!(err.to_string().contains("terrestrial"));
    }

    #[test]
    fn reception_type_round_trip() {
        assert_eq!(
            ReceptionType::parse("domicile").unwrap(),
            ReceptionType::Domicile
        );
        assert_eq!(
            ReceptionType::parse("exaltation").unwrap(),
            ReceptionType::Exaltation
        );
        assert!(ReceptionType::parse("detriment").is_err());
        let json = serde_json::to_string(&ReceptionType::Domicile).unwrap();
        assert_eq!(json, "\"domicile\"");
    }

    #[test]
    fn receptions_ring_defaults_like_pin() {
        // `MutualReceptionsModel` gives `receptions` a `default_factory=list`
        // (probed live at the pin: `{}` validates).
        let all: MutualReceptions = serde_json::from_value(serde_json::json!({})).unwrap();
        assert!(all.receptions.is_empty());
    }
}
