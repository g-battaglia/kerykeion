//! Configuration, derived-point and enrichment unit tests.
use super::enrichment::{enrich_nutation, gauquelin_sector_from_cusps};
use super::points::{inherit_antipode_provenance, inherit_lot_provenance};
use super::request::EnrichmentOptions;
use super::selection::resolve_active_points;
use super::workspace::Calculation;
use super::{BirthData, ChartConfiguration};
use crate::backend::TimeAngleService;
use crate::foundation::angles::WEEKDAY_NAMES;
use crate::foundation::angles::{normalize_degree, point_from_degree};
use crate::foundation::enums::{HouseName, ZodiacType};
use crate::foundation::error::{KerykeionError, Result};
use crate::foundation::models::ChartPoint;
use crate::foundation::points::{AstrologicalPoint, PointType};
use crate::foundation::systems::{HouseSystem, Perspective, SiderealMode};

/// Uniform 10° test ring running clockwise from 350°: `cusps[i]` opens
/// sector `i + 1`, sector 36 wraps across 0°.
fn uniform_gauquelin_ring() -> [f64; 36] {
    std::array::from_fn(|i| normalize_degree(350.0 - i as f64 * 10.0))
}

#[test]
fn gauquelin_cusp_snap_reads_axes_exactly() {
    let cusps = uniform_gauquelin_ring();
    assert_eq!(gauquelin_sector_from_cusps(350.0, &cusps), Some(1.0));
    assert_eq!(gauquelin_sector_from_cusps(0.0, &cusps), Some(36.0));
    assert_eq!(gauquelin_sector_from_cusps(10.0, &cusps), Some(35.0));
    // Within the 1e-4° snap tolerance, not an exact hit.
    assert_eq!(gauquelin_sector_from_cusps(350.000_05, &cusps), Some(1.0));
}

#[test]
fn gauquelin_fractional_interpolation_runs_clockwise() {
    let cusps = uniform_gauquelin_ring();
    assert_eq!(gauquelin_sector_from_cusps(345.0, &cusps), Some(1.5));
    assert_eq!(gauquelin_sector_from_cusps(335.0, &cusps), Some(2.5));
    // Sector 35 ends at the 0° seam (cusps[34] = 10°, cusps[35] = 0°)
    // while sector 36 spans (350°, 360°) clockwise into it.
    assert_eq!(gauquelin_sector_from_cusps(5.0, &cusps), Some(35.5));
    assert_eq!(gauquelin_sector_from_cusps(355.0, &cusps), Some(36.5));
}

#[test]
fn gauquelin_non_finite_longitude_returns_none() {
    let cusps = uniform_gauquelin_ring();
    assert_eq!(gauquelin_sector_from_cusps(f64::NAN, &cusps), None);
}

#[test]
fn config_rejects_tropical_with_mode() {
    let config = ChartConfiguration {
        zodiac_type: ZodiacType::Tropical,
        sidereal_mode: Some(SiderealMode::Lahiri),
        ..ChartConfiguration::default()
    };
    assert!(config.validate().is_err());
}

#[test]
fn config_defaults_sidereal_mode() {
    let config = ChartConfiguration {
        zodiac_type: ZodiacType::Sidereal,
        ..ChartConfiguration::default()
    };
    let validated = config.validate().unwrap();
    assert_eq!(validated.sidereal_mode, Some(SiderealMode::FaganBradley));
}

fn user_nakshatra_without_pair(zodiac_type: ZodiacType) -> ChartConfiguration {
    ChartConfiguration {
        zodiac_type,
        nakshatra_ayanamsa: Some(SiderealMode::User),
        custom_ayanamsa_t0: None,
        custom_ayanamsa_ayan_t0: None,
        ..ChartConfiguration::default()
    }
}

#[test]
fn user_nakshatra_without_pair_refused_only_on_casting_tropical_charts() {
    // Pin shape (probed at the pin): the pair is required only when the
    // chart would actually cast nakshatras on a non-sidereal zodiac.
    let err = user_nakshatra_without_pair(ZodiacType::Tropical)
        .validate_with_nakshatra_flag(true)
        .unwrap_err();
    assert!(matches!(err, KerykeionError::InvalidConfiguration(ref text)
            if text.starts_with("nakshatra_ayanamsa='USER' requires")));
    // The casting-chart `validate` keeps the strict gate.
    assert!(
        user_nakshatra_without_pair(ZodiacType::Tropical)
            .validate()
            .is_err()
    );
    // Without the toggle, and on a sidereal chart, the pin accepts.
    assert!(
        user_nakshatra_without_pair(ZodiacType::Tropical)
            .validate_with_nakshatra_flag(false)
            .is_ok()
    );
    assert!(
        user_nakshatra_without_pair(ZodiacType::Sidereal)
            .validate_with_nakshatra_flag(true)
            .is_ok()
    );
    // A complete USER definition casts anywhere.
    let paired = ChartConfiguration {
        custom_ayanamsa_t0: Some(2451545.0),
        custom_ayanamsa_ayan_t0: Some(23.86),
        ..user_nakshatra_without_pair(ZodiacType::Tropical)
    };
    assert!(paired.validate_with_nakshatra_flag(true).is_ok());
}

/// Scripted [`TimeAngleService`] locking the nutation word mapping:
/// `Some` words are served verbatim, `None` fails like an engine
/// without an ECL_NUT composition. Call counting proves the toggle
/// gate never reaches the backend when off.
struct NutStub {
    words: Option<[f64; 4]>,
    calls: std::cell::Cell<u32>,
    seen_jd: std::cell::Cell<f64>,
}

impl NutStub {
    fn serving(words: [f64; 4]) -> Self {
        NutStub {
            words: Some(words),
            calls: std::cell::Cell::new(0),
            seen_jd: std::cell::Cell::new(f64::NAN),
        }
    }

    fn refusing() -> Self {
        NutStub {
            words: None,
            calls: std::cell::Cell::new(0),
            seen_jd: std::cell::Cell::new(f64::NAN),
        }
    }
}

impl TimeAngleService for NutStub {
    fn engine(&self) -> crate::backend::EngineId {
        crate::backend::EngineId::Swiss
    }

    fn true_obliquity(&self, _julian_day: f64) -> Result<f64> {
        Ok(23.439_279_444)
    }

    fn greenwich_sidereal_time_hours(&self, _julian_day: f64) -> Result<f64> {
        Ok(0.0)
    }

    fn ecliptic_nutation(
        &self,
        julian_day: f64,
    ) -> Result<crate::foundation::models::NutationObliquity> {
        self.calls.set(self.calls.get() + 1);
        self.seen_jd.set(julian_day);
        self.words
            .map(|words| crate::foundation::models::NutationObliquity {
                true_obliquity: words[0],
                mean_obliquity: words[1],
                nutation_longitude: words[2],
                nutation_obliquity: words[3],
            })
            .ok_or_else(|| {
                KerykeionError::BackendFailure("nutation parameters: stub refusal".to_owned())
            })
    }
}

/// [`TimeAngleService`] without an `ecliptic_nutation` override:
/// locks the default refusal behind unserved engines.
struct NoNutStub;

impl TimeAngleService for NoNutStub {
    fn engine(&self) -> crate::backend::EngineId {
        crate::backend::EngineId::LibEphemeris
    }

    fn true_obliquity(&self, _julian_day: f64) -> Result<f64> {
        Ok(23.44)
    }

    fn greenwich_sidereal_time_hours(&self, _julian_day: f64) -> Result<f64> {
        Ok(0.0)
    }
}

fn nutation_calc(perspective: Perspective) -> Calculation {
    Calculation {
        name: "Nutation".to_owned(),
        city: "Rome".to_owned(),
        nation: "IT".to_owned(),
        lng: 12.5,
        lat: 41.9,
        altitude: None,
        tz_str: "Europe/Rome".to_owned(),
        year: 1990,
        month: 6,
        day: 15,
        hour: 14,
        minute: 30,
        local_iso: String::new(),
        utc_iso: String::new(),
        julian_day: 2_448_059.104_166_666_5,
        day_of_week: String::new(),
        config: ChartConfiguration::default(),
        perspective,
        zodiac: ZodiacType::Tropical,
        houses_system: HouseSystem::Placidus,
        active_points: Vec::new(),
        fixed_stars: Vec::new(),
        cusps: [0.0; 12],
        house_inputs: Default::default(),
        angle_houses: Vec::new(),
        vertex_longitude: 0.0,
        points: std::collections::HashMap::new(),
        calculated: Vec::new(),
        fixed_star_results: Vec::new(),
        warnings: Vec::new(),
        fallbacks: Vec::new(),
        is_diurnal: true,
        ayanamsa_value: None,
        gauquelin_sector_cusps: None,
        lunar_phase: None,
        ordinary_models: false,
        luminary_updates: Vec::new(),
        nutation: None,
        nakshatra_ayanamsa: None,
        nakshatra_ayanamsa_value: None,
    }
}

fn nutation_data(enabled: bool) -> EnrichmentOptions {
    EnrichmentOptions::from(&BirthData {
        calculate_nutation: enabled,
        ..BirthData::default()
    })
}

#[test]
fn house_inputs_reset_when_the_workspace_ring_changes() {
    let mut calc = nutation_calc(Perspective::ApparentGeocentric);
    let mut cusps = std::array::from_fn(|index| index as f64 * 30.0);
    calc.set_cusps(cusps);
    assert_eq!(calc.house_for(20.0).unwrap(), HouseName::FirstHouse);

    // The first window narrows, so retaining the former spans would put
    // this same longitude in the first house instead of the second.
    cusps[1] = 15.0;
    calc.set_cusps(cusps);
    assert_eq!(calc.house_for(20.0).unwrap(), HouseName::SecondHouse);
    assert_eq!(calc.house_for(35.0).unwrap(), HouseName::SecondHouse);
}

#[test]
fn nutation_words_map_in_pin_order() {
    let stub = NutStub::serving([23.439_291_1, 23.438_471_9, 0.001_234_5, -0.000_987_6]);
    let mut calc = nutation_calc(Perspective::ApparentGeocentric);
    enrich_nutation(&stub, &mut calc, &nutation_data(true));
    let nutation = calc.nutation.expect("served words populate the block");
    assert_eq!(nutation.true_obliquity, 23.439_291_1);
    assert_eq!(nutation.mean_obliquity, 23.438_471_9);
    assert_eq!(nutation.nutation_longitude, 0.001_234_5);
    assert_eq!(nutation.nutation_obliquity, -0.000_987_6);
    assert_eq!(stub.calls.get(), 1);
    assert_eq!(stub.seen_jd.get(), calc.julian_day);
}

#[test]
fn nutation_toggle_off_never_reaches_the_backend() {
    let stub = NutStub::refusing();
    let mut calc = nutation_calc(Perspective::ApparentGeocentric);
    enrich_nutation(&stub, &mut calc, &nutation_data(false));
    assert!(calc.nutation.is_none());
    assert_eq!(stub.calls.get(), 0);
}

#[test]
fn nutation_backend_failure_leaves_unset() {
    let stub = NutStub::refusing();
    let mut calc = nutation_calc(Perspective::ApparentGeocentric);
    enrich_nutation(&stub, &mut calc, &nutation_data(true));
    assert!(calc.nutation.is_none());
    assert_eq!(stub.calls.get(), 1);
}

#[test]
fn nutation_has_no_perspective_gate() {
    // The pin recomputes the words when the out-of-bounds block did
    // not fetch them, so a heliocentric chart still carries them.
    let stub = NutStub::serving([23.44, 23.43, 0.002, -0.001]);
    let mut calc = nutation_calc(Perspective::Heliocentric);
    enrich_nutation(&stub, &mut calc, &nutation_data(true));
    assert!(calc.nutation.is_some());
}

#[test]
fn unserved_time_angles_refuse_nutation_by_default() {
    let stub = NoNutStub;
    let error = stub
        .ecliptic_nutation(2_448_059.104_166_666_5)
        .expect_err("default refuses without an ECL_NUT composition");
    assert!(matches!(
        error,
        KerykeionError::UnsupportedCapability { .. }
    ));
    let mut calc = nutation_calc(Perspective::ApparentGeocentric);
    enrich_nutation(&stub, &mut calc, &nutation_data(true));
    assert!(calc.nutation.is_none());
}

#[test]
fn empty_active_points_rejected() {
    let mut stars = Vec::new();
    let result = resolve_active_points(Some(vec![]), Perspective::ApparentGeocentric, &mut stars);
    assert!(matches!(result, Err(KerykeionError::EmptyActivePoints(_))));
}

#[test]
fn center_body_dropped_with_warning() {
    let mut stars = Vec::new();
    let result = resolve_active_points(
        Some(vec![AstrologicalPoint::Sun, AstrologicalPoint::Moon]),
        Perspective::Heliocentric,
        &mut stars,
    )
    .unwrap();
    assert_eq!(result, vec![AstrologicalPoint::Moon]);
}

#[test]
fn weekday_names_stable() {
    assert_eq!(WEEKDAY_NAMES[0], "Monday");
}

fn provenance_point(
    name: &str,
    precision_class: Option<&str>,
    start: Option<f64>,
    end: Option<f64>,
    reviewed: Option<bool>,
) -> ChartPoint {
    let mut point =
        point_from_degree(100.0, name, PointType::AstrologicalPoint).expect("test point");
    point.precision_class = precision_class.map(str::to_owned);
    point.ephemeris_coverage_start_jd = start;
    point.ephemeris_coverage_end_jd = end;
    point.source_reviewed = reviewed;
    point
}

#[test]
fn antipode_inherits_full_precision_contract() {
    let primary = provenance_point("Sun", Some("ephemeris"), Some(1.0), Some(9.0), Some(true));
    let mut derived =
        point_from_degree(280.0, "Descendant", PointType::AstrologicalPoint).expect("test point");
    inherit_antipode_provenance(&mut derived, &primary);
    assert_eq!(derived.source.as_deref(), Some("Derived"));
    assert_eq!(derived.precision_class.as_deref(), Some("ephemeris"));
    assert_eq!(derived.ephemeris_coverage_start_jd, Some(1.0));
    assert_eq!(derived.ephemeris_coverage_end_jd, Some(9.0));
    assert_eq!(derived.source_reviewed, Some(true));
}

#[test]
fn antipode_of_unannotated_primary_stays_unannotated() {
    // House-geometry primaries carry no per-body coverage metadata: the
    // antipode declares Derived and inherits the absence.
    let primary = provenance_point("Ascendant", None, None, None, None);
    let mut derived =
        point_from_degree(280.0, "Descendant", PointType::AstrologicalPoint).expect("test point");
    inherit_antipode_provenance(&mut derived, &primary);
    assert_eq!(derived.source.as_deref(), Some("Derived"));
    assert_eq!(derived.precision_class, None);
    assert_eq!(derived.ephemeris_coverage_start_jd, None);
    assert_eq!(derived.ephemeris_coverage_end_jd, None);
    assert_eq!(derived.source_reviewed, None);
}

#[test]
fn lot_inherits_single_class_and_window_intersection() {
    // The Ascendant-like third primary reports nothing and must not
    // dilute the planetary contract.
    let sun = provenance_point("Sun", Some("ephemeris"), Some(1.0), Some(9.0), Some(true));
    let moon = provenance_point("Moon", Some("ephemeris"), Some(2.0), Some(8.0), Some(true));
    let ascendant = provenance_point("Ascendant", None, None, None, None);
    let mut part = point_from_degree(150.0, "Pars_Fortunae", PointType::AstrologicalPoint)
        .expect("test point");
    inherit_lot_provenance(&mut part, &[&sun, &moon, &ascendant]);
    assert_eq!(part.source.as_deref(), Some("Derived"));
    assert_eq!(part.precision_class.as_deref(), Some("ephemeris"));
    assert_eq!(part.ephemeris_coverage_start_jd, Some(2.0));
    assert_eq!(part.ephemeris_coverage_end_jd, Some(8.0));
    assert_eq!(part.source_reviewed, Some(true));
}

#[test]
fn lot_with_disagreeing_primaries_is_mixed_and_partially_reviewed() {
    let sun = provenance_point("Sun", Some("ephemeris"), Some(1.0), Some(9.0), Some(true));
    let moon = provenance_point(
        "Moon",
        Some("approximate"),
        Some(3.0),
        Some(7.0),
        Some(false),
    );
    let ascendant = provenance_point("Ascendant", None, None, None, None);
    let mut part = point_from_degree(150.0, "Pars_Fortunae", PointType::AstrologicalPoint)
        .expect("test point");
    inherit_lot_provenance(&mut part, &[&sun, &moon, &ascendant]);
    assert_eq!(part.precision_class.as_deref(), Some("mixed"));
    assert_eq!(part.ephemeris_coverage_start_jd, Some(3.0));
    assert_eq!(part.ephemeris_coverage_end_jd, Some(7.0));
    assert_eq!(part.source_reviewed, Some(false));
}

#[test]
fn lot_without_reporting_primaries_keeps_no_contract() {
    let ascendant = provenance_point("Ascendant", None, None, None, None);
    let mut part = point_from_degree(150.0, "Pars_Fortunae", PointType::AstrologicalPoint)
        .expect("test point");
    inherit_lot_provenance(&mut part, &[&ascendant]);
    assert_eq!(part.source.as_deref(), Some("Derived"));
    assert_eq!(part.precision_class, None);
    assert_eq!(part.ephemeris_coverage_start_jd, None);
    assert_eq!(part.ephemeris_coverage_end_jd, None);
    assert_eq!(part.source_reviewed, None);
}
