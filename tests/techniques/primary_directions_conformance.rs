//! Primary directions conformance using the same subject positions.
//!
//! Inputs are the owned fixtures in `validation/references/reference-primary-directions/`
//! (Kerykeion 6.0.3 + libephemeris 3.2.1, provenance in
//! `provenance.json`). The Rust side deserializes the reference speculum
//! entries into its own model and re-runs the pure direction loop plus the
//! entry-derivation math on identical inputs.
//!
//! Layering (and why the entry check allows 1e-4): the reference speculum
//! stores backend RA/dec already rounded to 4 decimals, so re-deriving
//! MD/semi-arc/pole/OA from them can differ from the full-precision
//! pipeline by up to twice the 4-decimal input quantum (2e-4 envelope;
//! instead consumes entries verbatim, so every directed payload must match
//! bit-exactly — including the half-even rounding, the 0.1-year floor, the
//! window clip and the stable timing sort.

use std::path::PathBuf;

use kerykeion_core::foundation::models::Subject;
use kerykeion_core::techniques::primary_directions::{
    PrimaryDirection, PrimaryDirectionOptions, RateKey, SpeculumEntry, build_speculum_entry,
    directions_from_speculum,
};

fn workspace() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).to_owned()
}

fn reference_dir() -> PathBuf {
    workspace().join("validation/references/reference-primary-directions")
}

fn load_json(name: &str) -> serde_json::Value {
    let text = std::fs::read_to_string(reference_dir().join(name)).unwrap();
    serde_json::from_str(&text).unwrap()
}

fn load_subject(key: &str) -> Subject {
    let text =
        std::fs::read_to_string(reference_dir().join(format!("subject_{key}.json"))).unwrap();
    serde_json::from_str(&text).expect("reference subject deserializes into Subject")
}

fn load_speculum(key: &str) -> Vec<SpeculumEntry> {
    let text =
        std::fs::read_to_string(reference_dir().join(format!("speculum_{key}.json"))).unwrap();
    serde_json::from_str(&text).expect("reference speculum deserializes")
}

fn load_directions(key: &str, stem: &str) -> Vec<PrimaryDirection> {
    let text =
        std::fs::read_to_string(reference_dir().join(format!("directions_{key}_{stem}.json")))
            .unwrap();
    serde_json::from_str(&text).expect("reference directions deserialize")
}

/// Entry derivation from 4-decimal backend outputs agrees within twice
/// the input quantum: each rounded RA/dec input carries up to 0.5e-4 of
/// error, the derivations amplify it by a slope of order unity here, and
/// the output rounds again (0.5e-4). Observed worst case is exactly one
/// 4th-decimal unit (e.g. pole 2.6353 vs 2.6354).
///
/// Horizon knife-edge: the Ascendant sits exactly on the horizon
/// (`|MD| = DSA` up to float noise), so the full-precision pipeline and
/// the rounded-input rebuild can take opposite above/below branches. The
/// branch is detected from the reference values (diurnal semi-arc equal to
/// `|MD|` within 1e-3: all four reference Ascendants qualify at 0.0, the
/// next-closest entry, sidereal Sun, has margin 2.36). On a knife-edge
/// either self-consistent branch is accepted — pole/OA/MD stay tight
/// because at ratio ~1 the pole recipe is branch-invariant — while every
/// other entry must match its branch exactly.
fn check_speculum_rebuild(key: &str) {
    let subject = load_subject(key);
    let reference = load_speculum(key);
    let meta = load_json("meta.json");
    let case = &meta["cases"][key];
    let ramc: f64 = case["ramc"].as_f64().unwrap();
    assert_eq!(reference.len(), 9, "{key}: nine direction points");
    for expected in &reference {
        let rebuilt = build_speculum_entry(
            &expected.name,
            expected.ecliptic_longitude,
            expected.right_ascension,
            expected.declination,
            ramc,
            subject.lat,
        );
        assert_eq!(rebuilt.name, expected.name);
        // Diurnal semi-arc as stored: `semi_arc` above the horizon,
        // `180 - semi_arc` below.
        let dsa_reference = if expected.is_above_horizon {
            expected.semi_arc
        } else {
            180.0 - expected.semi_arc
        };
        let knife_edge = (dsa_reference - expected.meridian_distance.abs()).abs() < 1e-3;
        if knife_edge {
            let same_branch = rebuilt.is_above_horizon == expected.is_above_horizon
                && (rebuilt.semi_arc - expected.semi_arc).abs() <= 2e-4;
            let complement_branch = rebuilt.is_above_horizon != expected.is_above_horizon
                && ((rebuilt.semi_arc + expected.semi_arc) - 180.0).abs() <= 2e-4;
            assert!(
                same_branch || complement_branch,
                "{key}.{}: knife-edge branch must stay self-consistent \
                 (above {} vs {}, semi_arc {} vs {})",
                expected.name,
                rebuilt.is_above_horizon,
                expected.is_above_horizon,
                rebuilt.semi_arc,
                expected.semi_arc
            );
        } else {
            assert_eq!(
                rebuilt.is_above_horizon, expected.is_above_horizon,
                "{key}.{}: not a horizon knife-edge",
                expected.name
            );
            assert!(
                (rebuilt.semi_arc - expected.semi_arc).abs() <= 2e-4,
                "{key}.{}.semi_arc: {} vs {}",
                expected.name,
                rebuilt.semi_arc,
                expected.semi_arc
            );
        }
        for (label, actual, wanted) in [
            (
                "ecliptic_longitude",
                rebuilt.ecliptic_longitude,
                expected.ecliptic_longitude,
            ),
            (
                "right_ascension",
                rebuilt.right_ascension,
                expected.right_ascension,
            ),
            ("declination", rebuilt.declination, expected.declination),
            (
                "meridian_distance",
                rebuilt.meridian_distance,
                expected.meridian_distance,
            ),
            ("pole", rebuilt.pole, expected.pole),
            (
                "oblique_ascension",
                rebuilt.oblique_ascension,
                expected.oblique_ascension,
            ),
        ] {
            assert!(
                (actual - wanted).abs() <= 2e-4,
                "{key}.{}.{label}: {actual} vs {wanted}",
                expected.name
            );
        }
    }
}

/// The direction loop on verbatim reference entries reproduces every
/// directed payload bit-exactly.
fn check_directions(key: &str, stem: &str) {
    let subject = load_subject(key);
    let speculum = load_speculum(key);
    let expected = load_directions(key, stem);
    let meta = load_json("meta.json");
    let case = &meta["cases"][key];
    let variant = &case["variants"][stem];
    let obliquity: f64 = case["obliquity"].as_f64().unwrap();
    let ayanamsa = subject.ayanamsa_value.unwrap_or(0.0);
    let rate_key = match variant.get("rate_key").and_then(|v| v.as_str()) {
        Some("naibod") => RateKey::Naibod,
        _ => RateKey::Ptolemy,
    };
    let max_years = variant
        .get("max_years")
        .and_then(|v| v.as_f64())
        .unwrap_or(100.0);
    let aspects: Vec<String> = variant
        .get("aspects")
        .and_then(|v| v.as_array())
        .map(|list| {
            list.iter()
                .map(|v| v.as_str().unwrap().to_owned())
                .collect()
        })
        .unwrap_or_else(|| {
            PrimaryDirectionOptions::default()
                .resolved_aspects()
                .unwrap()
        });
    let actual = directions_from_speculum(
        &speculum,
        ayanamsa,
        obliquity,
        &aspects,
        max_years,
        rate_key.degrees_per_year(),
    );
    assert_eq!(
        actual.len(),
        expected.len(),
        "{key}/{stem}: direction count"
    );
    for (index, (got, wanted)) in actual.iter().zip(expected.iter()).enumerate() {
        assert_eq!(got, wanted, "{key}/{stem}[{index}]");
    }
}

#[test]
fn rome_speculum_rebuild() {
    check_speculum_rebuild("rome");
}

#[test]
fn sydney_speculum_rebuild() {
    check_speculum_rebuild("sydney");
}

#[test]
fn sidereal_speculum_rebuild() {
    check_speculum_rebuild("sidereal");
}

#[test]
fn topo_speculum_rebuild() {
    check_speculum_rebuild("topo");
}

#[test]
fn rome_default_directions_exact() {
    check_directions("rome", "default");
}

#[test]
fn rome_naibod_directions_exact() {
    check_directions("rome", "naibod");
}

#[test]
fn rome_window_directions_exact() {
    check_directions("rome", "window");
}

#[test]
fn rome_subset_directions_exact() {
    check_directions("rome", "subset");
}

#[test]
fn sydney_default_directions_exact() {
    check_directions("sydney", "default");
}

#[test]
fn sidereal_default_directions_exact() {
    check_directions("sidereal", "default");
}

#[test]
fn topo_default_directions_exact() {
    check_directions("topo", "default");
}

#[test]
fn error_texts_match_source() {
    let errors = load_json("errors.json");
    let rate_err = RateKey::parse("bogus").unwrap_err().to_string();
    assert_eq!(rate_err, errors["rate_key"].as_str().unwrap());
    let years_err = PrimaryDirectionOptions {
        max_years: -1.0,
        ..Default::default()
    }
    .validated_max_years()
    .unwrap_err()
    .to_string();
    assert_eq!(years_err, errors["max_years_negative"].as_str().unwrap());
    let nan_err = PrimaryDirectionOptions {
        max_years: f64::NAN,
        ..Default::default()
    }
    .validated_max_years()
    .unwrap_err()
    .to_string();
    assert_eq!(nan_err, errors["max_years_nan"].as_str().unwrap());
    // Aspect-list refusal: identical rule set, modulo Rust Debug double
    // quotes vs the source repr single quotes around each name.
    let aspects_err = PrimaryDirectionOptions {
        aspects: Some(vec!["conjunction".to_owned(), "quincunx".to_owned()]),
        ..Default::default()
    }
    .resolved_aspects()
    .unwrap_err()
    .to_string();
    assert!(aspects_err.contains("quincunx"));
    assert!(aspects_err.contains("Valid values: conjunction, sextile, square, trine, opposition."));
    assert_eq!(
        aspects_err.replace('"', "'"),
        errors["aspects_unknown"].as_str().unwrap()
    );
}

/// Owned coordinate metadata, not a calculated or reference speculum.
fn stored_speculum_document() -> serde_json::Value {
    serde_json::json!({"name":"owned point","ecliptic_longitude":361.5,"right_ascension":12.5,
        "declination":-1.25,"meridian_distance":0.0,"semi_arc":1.0,
        "is_above_horizon":true,"pole":2.5,"oblique_ascension":25.0})
}

/// Stored direction labels are independent of calculation option vocabularies.
fn stored_direction_document() -> serde_json::Value {
    serde_json::json!({"promissor":"owned moving","significator":"owned receiving",
        "aspect":"free aspect","arc":12.5,"direction_years":1.0,"rate_key":"owned rate"})
}

#[test]
fn stored_speculum_entry_admits_all_declared_scalars() {
    let expected = stored_speculum_document();
    let mut raw = expected.clone();
    for (field, value) in [
        ("ecliptic_longitude", serde_json::json!("3.615e2")),
        ("right_ascension", serde_json::json!("1_2.5")),
        ("declination", serde_json::json!(" -1.25 ")),
        ("meridian_distance", serde_json::json!(false)),
        ("semi_arc", serde_json::json!(true)),
        ("pole", serde_json::json!("2.5")),
        ("oblique_ascension", serde_json::json!("2.5e1")),
        ("is_above_horizon", serde_json::json!("on")),
    ] {
        raw[field] = value;
    }
    let model: SpeculumEntry = serde_json::from_value(raw).unwrap();
    assert_eq!(serde_json::to_value(&model).unwrap(), expected);
    assert_eq!(
        serde_json::from_value::<SpeculumEntry>(expected).unwrap(),
        model
    );
}

#[test]
fn stored_primary_direction_admits_free_rate_and_default_converse() {
    let minimal = stored_direction_document();
    let direct: PrimaryDirection = serde_json::from_value(minimal.clone()).unwrap();
    assert!(!direct.is_converse);
    let mut expected = minimal.clone();
    expected["is_converse"] = serde_json::json!(false);
    assert_eq!(serde_json::to_value(&direct).unwrap(), expected);
    for rate in ["owned rate", "", "PT OLEMY", "naibod"] {
        let mut raw = minimal.clone();
        raw["rate_key"] = serde_json::json!(rate);
        raw["arc"] = serde_json::json!("1_2.5");
        raw["direction_years"] = serde_json::json!(true);
        raw["is_converse"] = serde_json::json!("off");
        let model: PrimaryDirection = serde_json::from_value(raw).unwrap();
        let canonical = serde_json::to_value(&model).unwrap();
        assert_eq!(canonical["rate_key"], serde_json::json!(rate));
        assert_eq!(model.arc, 12.5);
        assert_eq!(model.direction_years, 1.0);
        assert!(!model.is_converse);
        assert_eq!(
            serde_json::from_value::<PrimaryDirection>(canonical).unwrap(),
            model
        );
    }
    // Factory options retain their checked enum and existing supported keys.
    assert!(RateKey::parse("owned rate").is_err());
    assert_eq!(RateKey::parse("naibod").unwrap(), RateKey::Naibod);
}

#[test]
fn stored_primary_direction_and_speculum_lists_keep_order_and_duplicates() {
    let mut first = stored_direction_document();
    first["arc"] = serde_json::json!("12.5");
    let mut second = stored_direction_document();
    second["promissor"] = serde_json::json!("second body");
    second["is_converse"] = serde_json::json!(1);
    let directions: Vec<PrimaryDirection> =
        serde_json::from_value(serde_json::json!([first.clone(), second, first])).unwrap();
    assert_eq!(directions.len(), 3);
    assert_eq!(directions[0], directions[2]);
    assert_eq!(directions[1].promissor, "second body");
    assert!(directions[1].is_converse);
    let canonical = serde_json::to_value(&directions).unwrap();
    assert_eq!(
        serde_json::from_value::<Vec<PrimaryDirection>>(canonical).unwrap(),
        directions
    );
    let mut entry = stored_speculum_document();
    entry["pole"] = serde_json::json!("2.5");
    let entries: Vec<SpeculumEntry> =
        serde_json::from_value(serde_json::json!([entry.clone(), entry])).unwrap();
    assert_eq!(entries[0], entries[1]);
    let canonical = serde_json::to_value(&entries).unwrap();
    assert_eq!(canonical[0]["pole"], serde_json::json!(2.5));
    assert_eq!(
        serde_json::from_value::<Vec<SpeculumEntry>>(canonical).unwrap(),
        entries
    );
    assert!(
        serde_json::from_value::<Vec<PrimaryDirection>>(serde_json::json!([]))
            .unwrap()
            .is_empty()
    );
    assert!(serde_json::from_value::<Vec<SpeculumEntry>>(serde_json::Value::Null).is_err());
}

#[test]
fn stored_primary_models_keep_required_null_and_scalar_error_boundaries() {
    use serde_json::{Value, json};
    for (base, required, speculum) in [
        (
            stored_speculum_document(),
            &[
                "name",
                "ecliptic_longitude",
                "right_ascension",
                "declination",
                "meridian_distance",
                "semi_arc",
                "is_above_horizon",
                "pole",
                "oblique_ascension",
            ][..],
            true,
        ),
        (
            stored_direction_document(),
            &[
                "promissor",
                "significator",
                "aspect",
                "arc",
                "direction_years",
                "rate_key",
            ][..],
            false,
        ),
    ] {
        let error = |raw| {
            if speculum {
                serde_json::from_value::<SpeculumEntry>(raw).unwrap_err()
            } else {
                serde_json::from_value::<PrimaryDirection>(raw).unwrap_err()
            }
        };
        for field in required {
            let mut missing = base.clone();
            missing.as_object_mut().unwrap().remove(*field);
            assert!(error(missing).to_string().contains(*field));
            let mut null = base.clone();
            null[*field] = Value::Null;
            let _ = error(null);
        }
    }
    for (field, invalid) in [
        ("pole", json!("bad")),
        ("right_ascension", json!([])),
        ("is_above_horizon", json!(" true ")),
        ("is_above_horizon", json!(2)),
        ("name", json!(false)),
    ] {
        let mut raw = stored_speculum_document();
        raw[field] = invalid;
        assert!(serde_json::from_value::<SpeculumEntry>(raw).is_err());
    }
    for (field, invalid) in [
        ("arc", json!("bad")),
        ("direction_years", json!({})),
        ("is_converse", Value::Null),
        ("is_converse", json!(" true ")),
        ("is_converse", json!(2)),
        ("rate_key", json!(false)),
        ("promissor", json!(1)),
        ("significator", json!([])),
        ("aspect", json!({})),
    ] {
        let mut raw = stored_direction_document();
        raw[field] = invalid;
        assert!(serde_json::from_value::<PrimaryDirection>(raw).is_err());
    }
}

#[test]
fn horizon_contact_matches_the_pinned_speculum_rows() {
    #[derive(serde::Deserialize)]
    struct Case {
        case: String,
        latitude: f64,
        declination: f64,
        right_ascension: f64,
        speculum: SpeculumEntry,
    }

    let fixture = load_json("horizon_contact.json");
    let rows: Vec<Case> = serde_json::from_value(fixture["cases"].clone())
        .expect("the reference dumper stores ordered speculum cases");
    assert_eq!(rows.len(), 27);
    for row in rows {
        let derived = build_speculum_entry(
            "Ascendant",
            0.0,
            row.right_ascension,
            row.declination,
            0.0,
            row.latitude,
        );
        assert_eq!(
            derived, row.speculum,
            "{} at latitude {}, RA {}",
            row.case, row.latitude, row.right_ascension
        );
    }
}
