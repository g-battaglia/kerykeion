//! Horary indicators: significators and the considerations before judgment.
//!
//! Source at the pinned source: `kerykeion.horary.factory`
//! (`HoraryIndicatorsFactory`, `HOUSE_CUSP_FIELDS`,
//! `HOUSE_NAME_TO_NUMBER`, `EARLY_ASC_DEGREE`, `LATE_ASC_DEGREE`) together
//! with the models `HorarySignificatorModel`, `HoraryConsiderationModel` and
//! `HoraryIndicatorsModel` in `kerykeion.schemas.models`. The factory reuses
//! [`crate::analysis::receptions::MutualReceptionsFactory`] for the embedded receptions
//! and [`crate::analysis::dignities::get_domicile_ruler`] for the significator rulers.
//!
//! For a chart cast at the moment of a question the factory assembles:
//!
//! - the **querent** significator (ruler of the 1st-house cusp) and the
//!   **quesited** significator (ruler of the 7th-house cusp), each carrying
//!   the cusp sign, the ruler planet, and the ruler's sign, house (source
//!   spelling and number), retrograde flag and essential dignity;
//! - the **considerations before judgment**: exactly one Ascendant-degree
//!   consideration when the Ascendant degree is known (too early below 3°,
//!   too late at 27° and beyond, judgeable in between), an optional
//!   Moon-void consideration driven by the caller-supplied `is_moon_void`
//!   tri-state (`None` omits both keys rather than guessing), and Saturn in
//!   the 1st / 7th house cautions;
//! - the chart's **mutual receptions**.
//!
//! Two source details are preserved exactly:
//!
//! - the Ascendant degree is read from the true Ascendant point, **not** the
//!   first-house cusp: under Whole Sign the cusp sits at 0° of the rising
//!   sign, which would flag every Whole Sign chart as "too early". The cusp
//!   is only a fallback when the Ascendant point is absent;
//! - the model carries stable consideration **keys**, not display prose:
//!   wording belongs to the consuming product, the engine states the fact.
//!
//! Like the source, this is a terrestrial technique: house cusps, angles and
//! sign rulerships are read as seen from Earth, so a non-Earth-centered chart
//! is refused with
//! [`KerykeionError::InvalidConfiguration`]
//! rather than mixing frames.
//!
//! JSON field names match the Python models exactly.

use serde::{Deserialize, Serialize};

use crate::analysis::receptions::MutualReception;
use crate::foundation::enums::{HouseName, Sign};
use crate::foundation::error::KerykeionError;
use crate::foundation::models::Subject;

pub(crate) mod significators;
pub use significators::HorarySettings;

mod input;
pub use input::{HoraryInput, HoraryPointInput, HoraryPointRef, HorarySnapshot};

mod stored;
pub use stored::StoredHoraryDocument;

/// Ascendant degree below which the chart is too early to judge.
///
/// Mirrors `EARLY_ASC_DEGREE` in `kerykeion.horary.factory`. The comparison
/// is strict (`degree < 3.0`): exactly 3° is judgeable.
pub const EARLY_ASC_DEGREE: f64 = 3.0;

/// Ascendant degree at and beyond which the matter is already decided.
///
/// Mirrors `LATE_ASC_DEGREE` in `kerykeion.horary.factory`. The comparison is
/// inclusive (`degree >= 27.0`).
pub const LATE_ASC_DEGREE: f64 = 27.0;

/// Which consideration fired. The model carries this stable key, not display
/// prose; the classical reading travels in
/// [`HoraryConsiderationStatus`].
///
/// Source spellings match the `key` literal of `HoraryConsiderationModel`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HoraryConsiderationKey {
    /// Ascendant below 3°: too early to judge.
    #[serde(rename = "asc_early_degree")]
    AscEarlyDegree,
    /// Ascendant at 27° or beyond: already decided (too late).
    #[serde(rename = "asc_late_degree")]
    AscLateDegree,
    /// Ascendant between 3° and 27°: the chart may be judged.
    #[serde(rename = "asc_judgeable")]
    AscJudgeable,
    /// The Moon is void of course (caller-supplied fact).
    #[serde(rename = "moon_void")]
    MoonVoid,
    /// The Moon is not void of course (caller-supplied fact).
    #[serde(rename = "moon_not_void")]
    MoonNotVoid,
    /// Saturn occupies the 1st house.
    #[serde(rename = "saturn_in_first")]
    SaturnInFirst,
    /// Saturn occupies the 7th house.
    #[serde(rename = "saturn_in_seventh")]
    SaturnInSeventh,
}

impl HoraryConsiderationKey {
    /// Source spelling (`"asc_early_degree"`, ...).
    pub fn as_str(self) -> &'static str {
        match self {
            HoraryConsiderationKey::AscEarlyDegree => "asc_early_degree",
            HoraryConsiderationKey::AscLateDegree => "asc_late_degree",
            HoraryConsiderationKey::AscJudgeable => "asc_judgeable",
            HoraryConsiderationKey::MoonVoid => "moon_void",
            HoraryConsiderationKey::MoonNotVoid => "moon_not_void",
            HoraryConsiderationKey::SaturnInFirst => "saturn_in_first",
            HoraryConsiderationKey::SaturnInSeventh => "saturn_in_seventh",
        }
    }

    /// Parse a source spelling; anything else is
    /// [`KerykeionError::UnknownValue`].
    pub fn parse(value: &str) -> Result<Self, KerykeionError> {
        Ok(match value {
            "asc_early_degree" => HoraryConsiderationKey::AscEarlyDegree,
            "asc_late_degree" => HoraryConsiderationKey::AscLateDegree,
            "asc_judgeable" => HoraryConsiderationKey::AscJudgeable,
            "moon_void" => HoraryConsiderationKey::MoonVoid,
            "moon_not_void" => HoraryConsiderationKey::MoonNotVoid,
            "saturn_in_first" => HoraryConsiderationKey::SaturnInFirst,
            "saturn_in_seventh" => HoraryConsiderationKey::SaturnInSeventh,
            _ => {
                return Err(KerykeionError::UnknownValue {
                    setting: "horary_consideration_key",
                    value: value.to_owned(),
                });
            }
        })
    }
}

impl std::fmt::Display for HoraryConsiderationKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The classical reading of a consideration.
///
/// Source spellings match the `status` literal of `HoraryConsiderationModel`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HoraryConsiderationStatus {
    /// The fact supports judgment.
    Favorable,
    /// The fact counsels caution.
    Caution,
    /// The fact is neither favorable nor alarming.
    ///
    /// Part of the source `status` literal, kept so that spelling
    /// deserializes; the factory itself only ever emits
    /// [`HoraryConsiderationStatus::Favorable`] and
    /// [`HoraryConsiderationStatus::Caution`], as the pin does.
    Neutral,
}

impl HoraryConsiderationStatus {
    /// Source spelling (`"favorable"` / `"caution"` / `"neutral"`).
    pub fn as_str(self) -> &'static str {
        match self {
            HoraryConsiderationStatus::Favorable => "favorable",
            HoraryConsiderationStatus::Caution => "caution",
            HoraryConsiderationStatus::Neutral => "neutral",
        }
    }
}

impl std::fmt::Display for HoraryConsiderationStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One of the classical "considerations before judgment".
///
/// Mirrors `HoraryConsiderationModel`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HoraryConsideration {
    /// Which consideration fired.
    pub key: HoraryConsiderationKey,
    /// Its classical reading.
    pub status: HoraryConsiderationStatus,
}

/// The significator of a horary house, via classical rulership.
///
/// Mirrors `HorarySignificatorModel`: `house` 1 is the querent, 7 the
/// quesited. `ruler_house` keeps the engine spelling (`"First_House"`, ...)
/// while `ruler_house_number` is the same house as a number.
///
/// Stored numeric/boolean fields use the shared model scalar grammar without
/// calculating a significator. Optional nulls/defaults, label literals and free
/// dignity text remain declaration-owned; integer capacity is checked as i64.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HorarySignificator {
    /// Recorded house number (calculated querent 1, quesited 7). Stored signed
    /// metadata does not recompute or restrict that separate house index.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub house: i64,
    /// Sign on that house cusp.
    #[serde(default)]
    pub sign: Option<Sign>,
    /// Traditional ruler of that sign — the significator planet. Stored JSON
    /// requires an exact classical label from [`crate::analysis::dignities::DIGNITY_PLANETS`];
    /// omission and explicit null retain None.
    #[serde(
        default,
        deserialize_with = "crate::analysis::dignities::deserialize_optional_classical_planet"
    )]
    pub ruler: Option<String>,
    /// Sign the ruler occupies in the chart.
    #[serde(default)]
    pub ruler_sign: Option<Sign>,
    /// House the ruler occupies, in the engine spelling.
    #[serde(default)]
    pub ruler_house: Option<HouseName>,
    /// Recorded ruler-house number, retaining signed stored metadata. Factory
    /// results use the existing checked house-number calculation.
    #[serde(
        default,
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub ruler_house_number: Option<i64>,
    /// Whether the ruler is retrograde.
    #[serde(
        default,
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub ruler_retrograde: Option<bool>,
    /// The ruler's essential dignity, when the chart was computed with
    /// dignities enabled (`None` otherwise — never an error).
    #[serde(default)]
    pub essential_dignity: Option<String>,
}

/// Horary significators and considerations for a question chart.
///
/// Mirrors `HoraryIndicatorsModel`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HoraryIndicators {
    /// Significator of the 1st house (the querent).
    pub querent: HorarySignificator,
    /// Significator of the 7th house (the quesited).
    pub quesited: HorarySignificator,
    /// The Ascendant's degree within its sign (0–30), read from the true
    /// Ascendant point — not the first-house cusp.
    ///
    /// Calculated records retain the existing Ascendant/first-cusp selection.
    /// Stored records may omit this optional field or supply null; present
    /// numeric input uses the shared model scalar grammar without recalculation.
    #[serde(
        default,
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub ascendant_degree: Option<f64>,
    /// The classical considerations before judgment, in source emission
    /// order: the single Ascendant-degree entry first, then the optional
    /// Moon entry, then the Saturn entries.
    ///
    /// The pin gives this ring a `default_factory=list`, so an omitted key
    /// reads empty.
    #[serde(default)]
    pub considerations: Vec<HoraryConsideration>,
    /// Mutual receptions among the classical planets.
    ///
    /// The pin gives this ring a `default_factory=list`, so an omitted key
    /// reads empty.
    #[serde(default)]
    pub mutual_receptions: Vec<MutualReception>,
}

/// House cusp for a one-based house number (1–12).
///
/// Mirrors the `HOUSE_CUSP_FIELDS` lookup in `kerykeion.horary.factory`
/// (house 1 reads `first_house`, and so on). Numbers outside 1–12 yield
/// `None` and degrade to a house-only significator; the pin only ever
/// passes 1 and 7 through `_significator`, so out-of-range calls have no
/// pin counterpart.
pub fn house_cusp(subject: &Subject, house: u8) -> Option<&crate::foundation::models::ChartPoint> {
    match house {
        1 => Some(&subject.first_house),
        2 => Some(&subject.second_house),
        3 => Some(&subject.third_house),
        4 => Some(&subject.fourth_house),
        5 => Some(&subject.fifth_house),
        6 => Some(&subject.sixth_house),
        7 => Some(&subject.seventh_house),
        8 => Some(&subject.eighth_house),
        9 => Some(&subject.ninth_house),
        10 => Some(&subject.tenth_house),
        11 => Some(&subject.eleventh_house),
        12 => Some(&subject.twelfth_house),
        _ => None,
    }
}

/// Assemble horary significators, considerations, and receptions.
///
/// Mirrors `HoraryIndicatorsFactory::from_subject`.
///
/// `is_moon_void` carries the void-of-course verdict from the separate
/// void-of-course search: `None` omits both Moon considerations rather than
/// guessing, `Some(true)` records `moon_void` (caution) and `Some(false)`
/// records `moon_not_void` (favorable).
///
/// # Errors
///
/// Returns
/// [`KerykeionError::InvalidConfiguration`]
/// when the chart's perspective is not terrestrial, mirroring the source
/// `KerykeionException` raised via `has_terrestrial_frame`.
///
/// # Example
///
/// ```rust
/// use kerykeion_core::analysis::horary::{HoraryConsiderationKey, HoraryConsiderationStatus};
///
/// assert_eq!(HoraryConsiderationKey::AscJudgeable.as_str(), "asc_judgeable");
/// assert_eq!(HoraryConsiderationStatus::Caution.as_str(), "caution");
/// ```
pub struct HoraryIndicatorsFactory;

impl HoraryIndicatorsFactory {
    /// Build indicators using public tables captured at the call boundary.
    /// Units and frame requirements match [`Self::from_subject`]. The input
    /// subject and settings are borrowed; no ephemeris or Python callback runs.
    pub fn with_settings<S: HoraryInput + ?Sized>(
        subject: &S,
        is_moon_void: Option<bool>,
        settings: &HorarySettings,
    ) -> Result<HoraryIndicators, KerykeionError> {
        significators::horary_with_settings(subject, is_moon_void, settings)
    }

    /// Build the indicators for a question chart.
    pub fn from_subject(
        subject: &Subject,
        is_moon_void: Option<bool>,
    ) -> Result<HoraryIndicators, KerykeionError> {
        significators::horary(subject, is_moon_void)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::foundation::enums::ZodiacType;
    use crate::foundation::models::ChartPoint;
    use crate::foundation::points::PointType;
    use crate::foundation::systems::{HouseSystem, Perspective};

    fn point(name: &str, abs_pos: f64, house: Option<HouseName>) -> ChartPoint {
        let sign_num = (abs_pos.div_euclid(30.0) as u8).min(11);
        let sign = Sign::ORDERED[usize::from(sign_num)];
        ChartPoint {
            name: name.to_owned(),
            quality: sign.quality(),
            element: sign.element(),
            sign,
            sign_num,
            position: abs_pos.rem_euclid(30.0),
            abs_pos: abs_pos.rem_euclid(360.0),
            emoji: String::new(),
            point_type: PointType::AstrologicalPoint,
            house,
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

    /// Minimal terrestrial subject: uniform whole-sign cusps (cusp i at
    /// `i * 30°`), caller-chosen Ascendant position and planets.
    #[allow(clippy::too_many_lines)]
    pub(super) fn horary_subject(
        asc_pos: f64,
        planets: &[(usize, f64, Option<HouseName>)],
    ) -> Subject {
        let cusp = |i: u8| {
            let mut cusp = point(
                HouseName::from_number(i + 1).unwrap().as_str(),
                f64::from(i) * 30.0,
                None,
            );
            cusp.point_type = PointType::House;
            cusp
        };
        let mut slots: [Option<ChartPoint>; 7] = [None, None, None, None, None, None, None];
        for (index, abs, house) in planets {
            let names = [
                "Sun", "Moon", "Mercury", "Venus", "Mars", "Jupiter", "Saturn",
            ];
            slots[*index] = Some(point(names[*index], *abs, *house));
        }
        let [sun, moon, mercury, venus, mars, jupiter, saturn] = slots;
        let mut ascendant = point("Ascendant", asc_pos, None);
        ascendant.point_type = PointType::AstrologicalPoint;
        Subject {
            name: "Question".to_owned(),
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
            houses_system_identifier: HouseSystem::WholeSign,
            houses_system_name: "Whole Sign".to_owned(),
            perspective_type: Perspective::ApparentGeocentric,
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
            ascendant: Some(ascendant),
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
    fn significators_follow_classical_rulership() {
        // 1st cusp Aries -> Mars; 7th cusp Libra -> Venus.
        let mut subject = horary_subject(
            15.0,
            &[
                (4, 220.0, Some(HouseName::EighthHouse)),
                (3, 300.0, Some(HouseName::EleventhHouse)),
            ],
        );
        if let Some(mars) = subject.mars.as_mut() {
            mars.essential_dignity = Some("Domicile".to_owned());
        }
        let out = HoraryIndicatorsFactory::from_subject(&subject, None).unwrap();
        assert_eq!(out.querent.house, 1);
        assert_eq!(out.quesited.house, 7);
        assert_eq!(out.querent.sign, Some(sign("Ari")));
        assert_eq!(out.querent.ruler.as_deref(), Some("Mars"));
        assert_eq!(out.querent.ruler_sign, Some(sign("Sco")));
        assert_eq!(out.querent.ruler_house, Some(HouseName::EighthHouse));
        assert_eq!(out.querent.ruler_house_number, Some(8));
        assert_eq!(out.querent.ruler_retrograde, Some(false));
        assert_eq!(out.querent.essential_dignity.as_deref(), Some("Domicile"));
        assert_eq!(out.quesited.ruler.as_deref(), Some("Venus"));
        assert_eq!(out.quesited.ruler_house_number, Some(11));
    }

    fn sign(code: &str) -> Sign {
        Sign::ORDERED
            .into_iter()
            .find(|s| s.code() == code)
            .unwrap()
    }

    #[test]
    fn ascendant_degree_comes_from_the_point_not_the_cusp() {
        // Whole-sign first cusp sits at 0°; the degree must be the
        // Ascendant point's 15°.
        let subject = horary_subject(15.0, &[]);
        let out = HoraryIndicatorsFactory::from_subject(&subject, None).unwrap();
        assert_eq!(out.ascendant_degree, Some(15.0));
        assert_eq!(subject.first_house.position, 0.0);
    }

    #[test]
    fn ascendant_boundaries_are_exact() {
        for (degree, key) in [
            (0.0, HoraryConsiderationKey::AscEarlyDegree),
            (2.999, HoraryConsiderationKey::AscEarlyDegree),
            (3.0, HoraryConsiderationKey::AscJudgeable),
            (15.0, HoraryConsiderationKey::AscJudgeable),
            (26.999, HoraryConsiderationKey::AscJudgeable),
            (27.0, HoraryConsiderationKey::AscLateDegree),
            (29.99, HoraryConsiderationKey::AscLateDegree),
        ] {
            let subject = horary_subject(degree, &[]);
            let out = HoraryIndicatorsFactory::from_subject(&subject, None).unwrap();
            let asc_keys: Vec<_> = out
                .considerations
                .iter()
                .filter(|c| {
                    matches!(
                        c.key,
                        HoraryConsiderationKey::AscEarlyDegree
                            | HoraryConsiderationKey::AscLateDegree
                            | HoraryConsiderationKey::AscJudgeable
                    )
                })
                .collect();
            assert_eq!(asc_keys.len(), 1, "degree {degree}");
            assert_eq!(asc_keys[0].key, key, "degree {degree}");
        }
    }

    #[test]
    fn moon_void_is_tri_state() {
        let subject = horary_subject(15.0, &[]);
        let keys = |void: Option<bool>| {
            HoraryIndicatorsFactory::from_subject(&subject, void)
                .unwrap()
                .considerations
                .iter()
                .map(|c| c.key)
                .collect::<Vec<_>>()
        };
        assert!(!keys(None).contains(&HoraryConsiderationKey::MoonVoid));
        assert!(!keys(None).contains(&HoraryConsiderationKey::MoonNotVoid));
        assert!(keys(Some(true)).contains(&HoraryConsiderationKey::MoonVoid));
        assert!(keys(Some(false)).contains(&HoraryConsiderationKey::MoonNotVoid));
    }

    #[test]
    fn saturn_consideration_matches_its_house() {
        let first = horary_subject(15.0, &[(6, 10.0, Some(HouseName::FirstHouse))]);
        let keys_first = HoraryIndicatorsFactory::from_subject(&first, None)
            .unwrap()
            .considerations
            .iter()
            .map(|c| c.key)
            .collect::<Vec<_>>();
        assert!(keys_first.contains(&HoraryConsiderationKey::SaturnInFirst));

        let seventh = horary_subject(15.0, &[(6, 190.0, Some(HouseName::SeventhHouse))]);
        let keys_seventh = HoraryIndicatorsFactory::from_subject(&seventh, None)
            .unwrap()
            .considerations
            .iter()
            .map(|c| c.key)
            .collect::<Vec<_>>();
        assert!(keys_seventh.contains(&HoraryConsiderationKey::SaturnInSeventh));

        let tenth = horary_subject(15.0, &[(6, 280.0, Some(HouseName::TenthHouse))]);
        let keys_tenth = HoraryIndicatorsFactory::from_subject(&tenth, None)
            .unwrap()
            .considerations
            .iter()
            .map(|c| c.key)
            .collect::<Vec<_>>();
        assert!(!keys_tenth.contains(&HoraryConsiderationKey::SaturnInFirst));
        assert!(!keys_tenth.contains(&HoraryConsiderationKey::SaturnInSeventh));
    }

    #[test]
    fn non_terrestrial_chart_is_refused() {
        let mut subject = horary_subject(15.0, &[]);
        subject.perspective_type = Perspective::Heliocentric;
        let err = HoraryIndicatorsFactory::from_subject(&subject, None).unwrap_err();
        assert!(err.to_string().contains("terrestrial"));
    }

    #[test]
    fn consideration_key_round_trip() {
        assert_eq!(
            HoraryConsiderationKey::parse("saturn_in_seventh").unwrap(),
            HoraryConsiderationKey::SaturnInSeventh
        );
        assert!(HoraryConsiderationKey::parse("asc_scorpio").is_err());
        let json = serde_json::to_string(&HoraryConsiderationKey::MoonVoid).unwrap();
        assert_eq!(json, "\"moon_void\"");
    }

    #[test]
    fn indicator_rings_default_like_pin() {
        // `HoraryIndicatorsModel` gives `considerations`/`mutual_receptions`
        // `default_factory=list` arms (probed live at the pin).
        let indicators: HoraryIndicators = serde_json::from_value(serde_json::json!({
            "querent": {"house": 1},
            "quesited": {"house": 7},
        }))
        .unwrap();
        assert!(indicators.considerations.is_empty() && indicators.mutual_receptions.is_empty());
        assert!(indicators.ascendant_degree.is_none());
    }
}
