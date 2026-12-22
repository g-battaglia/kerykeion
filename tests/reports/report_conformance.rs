//! Conformance of [`ReportGenerator`] against pinned-Python reference texts.
//!
//! The inputs under `validation/references/reference-report/` are owned
//! Kerykeion-6.0.3/LibEphemeris fixtures with explicit engine identity (see
//! `provenance.json` and `tools/reference/dump_report_reference.py`): each `.input.json`
//! holds the exact model the Python `ReportGenerator` rendered, and each
//! `.expected.txt` holds its output text plus one trailing newline. The Rust
//! generator deserializes the same inputs into its own models and must
//! re-render them byte-identically: pure formatting agreement, independent of
//! the calculated ephemeris positions.
//!
//! Single composite wheels attach the existing original borrowed composite,
//! retaining parent/type metadata without changing the generic wheel model.
//!
//! Return inputs retain their canonical base-metadata owner in standalone,
//! single and dual models. Optional location/ISO values remain optional; no
//! civil fields are derived. The actual return_type supplies nominal return
//! identity, independently of display names.

use std::fs;
use std::path::PathBuf;

use kerykeion_core::analysis::dominants::Dominants;
use kerykeion_core::analysis::horary::HoraryIndicators;
use kerykeion_core::analysis::receptions::MutualReceptions;
use kerykeion_core::foundation::models::Subject;
use kerykeion_core::reports::report::{ReportGenerator, ReportModel};
use kerykeion_core::sky::moon_phase::MoonPhaseOverview;
use kerykeion_core::subjects::chart_data::{AnySubject, DualChartData, SingleChartData};
use kerykeion_core::subjects::composite::CompositeSubject;
use kerykeion_core::techniques::firdaria::Firdaria;
use kerykeion_core::techniques::profections::Profections;
use kerykeion_core::techniques::returns::return_subject_from_model_document;
use kerykeion_core::techniques::zodiacal_releasing::ZodiacalReleasing;

fn reference_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("validation/references/reference-report")
}

fn input_value(name: &str) -> serde_json::Value {
    let path = reference_dir().join(format!("{name}.input.json"));
    serde_json::from_str(&fs::read_to_string(&path).expect("read input"))
        .unwrap_or_else(|_| panic!("parse {name}.input.json"))
}

fn expected_text(name: &str) -> String {
    let path = reference_dir().join(format!("{name}.expected.txt"));
    let text = fs::read_to_string(&path).expect("read expected");
    text.strip_suffix('\n').unwrap_or(&text).to_owned()
}

/// Byte-exact comparison with a located first difference.
fn check(name: &str, actual: &str) {
    let expected = expected_text(name);
    if actual != expected {
        let actual_lines: Vec<&str> = actual.lines().collect();
        let expected_lines: Vec<&str> = expected.lines().collect();
        let first = actual_lines
            .iter()
            .zip(expected_lines.iter())
            .position(|(a, b)| a != b)
            .unwrap_or_else(|| actual_lines.len().min(expected_lines.len()));
        panic!(
            "{name}: report differs (actual {} lines, expected {} lines; first diff at line {}):\nactual:   {:?}\nexpected: {:?}",
            actual_lines.len(),
            expected_lines.len(),
            first + 1,
            actual_lines.get(first),
            expected_lines.get(first),
        );
    }
}

fn subject_case(name: &str) {
    let subject: Subject = serde_json::from_value(input_value(name)).expect("deserialize Subject");
    let text = ReportGenerator::with_defaults(ReportModel::Subject(&subject))
        .generate_report(None, None)
        .unwrap();
    check(name, &text);
}

#[test]
fn subject_report_matches_reference() {
    subject_case("subject");
}

#[test]
fn empty_used_house_name_keeps_requested_name_in_subject_and_report() {
    let mut subject: Subject = serde_json::from_value(input_value("subject")).unwrap();
    let code = subject.houses_system_identifier.code().to_string();
    subject.polar_house_fallbacks = serde_json::from_value(serde_json::json!([{
        "strategy": "substitute_system",
        "requested_house_system_identifier": code,
        "used_house_system_identifier": "O",
        "used_house_system_name": "",
        "latitude": 70.0,
        "used_latitude": 70.0,
        "message": "synthetic stored metadata"
    }]))
    .unwrap();
    assert_eq!(
        subject.effective_house_system_name(),
        subject.houses_system_name
    );
    let actual = ReportGenerator::with_defaults(ReportModel::Subject(&subject))
        .generate_report(None, None)
        .unwrap();
    assert!(actual.contains(&subject.houses_system_name));
}

#[test]
fn enriched_subject_report_matches_reference() {
    subject_case("subject_enriched");
}

#[test]
fn stored_midpoint_field_uses_existing_point_table() {
    use kerykeion_core::reports::report::subject_sections::SubjectSection;
    let mut subject: Subject = serde_json::from_value(input_value("subject_enriched")).unwrap();
    let mut midpoint = subject.sun.as_ref().unwrap().clone();
    midpoint.name = "Synthetic_midpoint".to_owned();
    subject.active_midpoints = vec![midpoint];
    let text = ReportGenerator::with_defaults(ReportModel::Subject(&subject))
        .subject_section(SubjectSection::Midpoints, Some("Midpoints"))
        .unwrap();
    assert!(text.contains("Synthetic midpoint"));
    assert!(text.contains("Point"));
    subject.active_midpoints.clear();
    assert_eq!(
        ReportGenerator::with_defaults(ReportModel::Subject(&subject))
            .subject_section(SubjectSection::Midpoints, Some("Midpoints"))
            .unwrap(),
        ""
    );
}

#[test]
fn return_and_davison_forward_stored_midpoints_without_model_changes() {
    use kerykeion_core::reports::report::subject_sections::SubjectSection;
    std::thread::Builder::new()
        .stack_size(256 * 1024 * 1024)
        .spawn(|| {
            let mut returned =
                return_subject_from_model_document(&input_value("return_subject")).unwrap();
            let mut point = returned.subject.sun.as_ref().unwrap().clone();
            point.name = "Stored_midpoint".to_owned();
            returned.subject.active_midpoints = vec![point];
            let report = ReportGenerator::with_defaults(ReportModel::Return(&returned))
                .subject_section(SubjectSection::Midpoints, None)
                .unwrap();
            assert!(report.contains("Stored midpoint"));
            let mut composite = composite_from_source(input_value("composite_subject"));
            assert_eq!(
                ReportGenerator::with_defaults(ReportModel::Composite(&composite))
                    .subject_section(SubjectSection::Midpoints, None)
                    .unwrap(),
                ""
            );
            composite.composite_chart_type =
                kerykeion_core::subjects::composite::CompositeChartType::Davison;
            composite.subject.active_midpoints = returned.subject.active_midpoints.clone();
            let report = ReportGenerator::with_defaults(ReportModel::Composite(&composite))
                .subject_section(SubjectSection::Midpoints, None)
                .unwrap();
            assert!(report.contains("Stored midpoint"));
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn empty_dignity_string_is_falsy_and_selected_value_is_rendered() {
    use kerykeion_core::reports::report::subject_sections::SubjectSection;
    let mut subject: Subject = serde_json::from_value(input_value("subject_enriched")).unwrap();
    subject.active_points = vec![kerykeion_core::foundation::points::AstrologicalPoint::Sun];
    subject.sun.as_mut().unwrap().essential_dignity = Some(String::new());
    assert_eq!(
        ReportGenerator::with_defaults(ReportModel::Subject(&subject))
            .subject_section(SubjectSection::Dignities, Some("Dignities"))
            .unwrap(),
        ""
    );
    subject.sun.as_mut().unwrap().essential_dignity = Some("Synthetic dignity".to_owned());
    let text = ReportGenerator::with_defaults(ReportModel::Subject(&subject))
        .subject_section(SubjectSection::Dignities, Some("Dignities"))
        .unwrap();
    assert!(text.contains("Synthetic dignity"));
    assert!(text.contains("Dignity"));
}

#[test]
fn stored_mansion_truth_and_none_defaults_use_shared_policy() {
    use kerykeion_core::reports::report::subject_sections::SubjectSection;
    let mut subject: Subject = serde_json::from_value(input_value("subject_enriched")).unwrap();
    subject.active_points = vec![kerykeion_core::foundation::points::AstrologicalPoint::Sun];
    let point = subject.sun.as_mut().unwrap();
    point.nakshatra = Some(String::new());
    assert_eq!(
        ReportGenerator::with_defaults(ReportModel::Subject(&subject))
            .subject_section(SubjectSection::Nakshatras, Some("Mansions"))
            .unwrap(),
        ""
    );
    let point = subject.sun.as_mut().unwrap();
    point.nakshatra = Some("Synthetic mansion".to_owned());
    point.nakshatra_number = Some(0);
    point.nakshatra_pada = None;
    point.nakshatra_lord = Some(String::new());
    let text = ReportGenerator::with_defaults(ReportModel::Subject(&subject))
        .subject_section(SubjectSection::Nakshatras, Some("Mansions"))
        .unwrap();
    assert!(text.contains("Synthetic mansion"));
    assert!(text.contains("| 0"));
    assert!(text.contains("| -"));
}

#[test]
fn return_stored_zero_sector_and_first_clamp_note_use_shared_policy() {
    use kerykeion_core::reports::report::subject_sections::SubjectSection;
    let mut returned = return_subject_from_model_document(&input_value("return_subject")).unwrap();
    returned.subject.active_points =
        vec![kerykeion_core::foundation::points::AstrologicalPoint::Sun];
    returned.subject.sun.as_mut().unwrap().gauquelin_sector = Some(0.0);
    returned.subject.polar_house_fallbacks = serde_json::from_value(serde_json::json!([
        {
            "strategy": "clamp_latitude", "requested_house_system_identifier": "P",
            "used_house_system_identifier": "P", "latitude": 70.0, "used_latitude": 60.0,
            "message": "synthetic irrelevant stored record"
        },
        {
            "strategy": "clamp_latitude", "requested_house_system_identifier": "G",
            "used_house_system_identifier": "G", "latitude": 70.0, "used_latitude": 60.0,
            "message": "synthetic stored record"
        },
        {
            "strategy": "clamp_latitude", "requested_house_system_identifier": "G",
            "used_house_system_identifier": "G", "latitude": 80.0, "used_latitude": 50.0,
            "message": "synthetic later stored record"
        }
    ]))
    .unwrap();
    let text = ReportGenerator::with_defaults(ReportModel::Return(&returned))
        .subject_section(SubjectSection::Gauquelin, Some("Sectors"))
        .unwrap();
    assert!(text.contains("0.00"));
    assert!(text.contains("60.0000° not 70.0000°"));
    assert!(!text.contains("50.0000°"));
}

#[test]
fn explicit_catalog_metadata_uses_shared_stars_section_without_changing_legacy_default() {
    use kerykeion_core::reports::report::subject_sections::SubjectSection;
    use kerykeion_core::sky::fixed_stars::FixedStarMetadata;
    let mut subject: Subject = serde_json::from_value(input_value("subject_enriched"))
        .expect("deserialize existing owned subject");
    // Reuse one owned input's existing scalar fields; only synthetic name and
    // section membership change. No provider runs and no reference is written.
    let mut star = subject.sun.as_ref().expect("owned point").clone();
    star.name = "Synthetic star".to_owned();
    subject.fixed_stars = vec![star];
    let metadata = [FixedStarMetadata {
        name: subject.fixed_stars[0].name.clone(),
        slug: kerykeion_core::sky::fixed_stars::star_slug(&subject.fixed_stars[0].name),
        hip_number: None,
        nomenclature: None,
        magnitude: None,
        constellation: Some("Synthetic sky label".to_owned()),
    }];
    let generator = ReportGenerator::with_defaults(ReportModel::Subject(&subject));
    let legacy = generator
        .subject_section(SubjectSection::Stars, Some("Stars"))
        .unwrap();
    assert!(!legacy.contains("Constellation"));
    let linked = generator
        .with_catalog_metadata(&metadata)
        .subject_section(SubjectSection::Stars, Some("Stars"))
        .unwrap();
    assert!(linked.contains("Constellation"));
    assert!(linked.contains("Synthetic sky label"));
    assert!(linked.contains(&subject.fixed_stars[0].name));
    let empty = generator
        .with_catalog_metadata(&[])
        .subject_section(SubjectSection::Stars, Some("Stars"))
        .unwrap();
    assert_eq!(empty, legacy);
}

#[test]
fn single_shared_builder_retains_configured_catalog_metadata() {
    use kerykeion_core::sky::fixed_stars::FixedStarMetadata;
    let mut chart: Box<SingleChartData> =
        serde_json::from_value(input_value("single_natal")).expect("owned chart");
    let mut star = chart.subject.sun.as_ref().expect("owned point").clone();
    star.name = "Synthetic catalog slot".to_owned();
    chart.subject.fixed_stars = vec![star];
    let metadata = [FixedStarMetadata {
        name: chart.subject.fixed_stars[0].name.clone(),
        slug: "synthetic-catalog-slot".to_owned(),
        hip_number: None,
        nomenclature: None,
        magnitude: None,
        constellation: Some("Synthetic sky label".to_owned()),
    }];
    let generator = ReportGenerator::with_defaults(ReportModel::SingleChart(&chart));
    let legacy = generator
        .sections_with_limit(
            false,
            kerykeion_core::reports::report::presentation::PresentationLimit::Unlimited,
        )
        .unwrap();
    let linked = generator
        .with_catalog_metadata(&metadata)
        .sections_with_limit(
            false,
            kerykeion_core::reports::report::presentation::PresentationLimit::Unlimited,
        )
        .unwrap();
    assert_eq!(legacy.len(), 15);
    assert!(!legacy[3].contains("Constellation"));
    assert!(linked[3].contains("Constellation"));
    assert!(linked[3].contains("Synthetic sky label"));
    assert_eq!(legacy[0], linked[0]);
}

/// The public typed API keeps stored defaults and explicit unlimited override
/// while its existing renderers are invoked by the shared generation owner.
#[test]
fn shared_generation_preserves_typed_defaults_and_explicit_unlimited_override() {
    let chart: Box<SingleChartData> =
        serde_json::from_value(input_value("single_natal")).expect("owned chart input");
    let generator = ReportGenerator::new(ReportModel::SingleChart(&chart), false, Some(0));
    check(
        "single_natal_noaspects",
        &generator.generate_report(None, None).unwrap(),
    );
    check(
        "single_natal",
        &generator.generate_report(Some(true), Some(None)).unwrap(),
    );
}

#[test]
fn single_natal_variants_match_reference() {
    let chart: Box<SingleChartData> =
        serde_json::from_value(input_value("single_natal")).expect("deserialize chart");
    let full = ReportGenerator::with_defaults(ReportModel::SingleChart(&chart))
        .generate_report(None, None)
        .unwrap();
    check("single_natal", &full);
    let capped = ReportGenerator::with_defaults(ReportModel::SingleChart(&chart))
        .generate_report(None, Some(Some(5)))
        .unwrap();
    check("single_natal_capped", &capped);
    let bare = ReportGenerator::with_defaults(ReportModel::SingleChart(&chart))
        .generate_report(Some(false), None)
        .unwrap();
    check("single_natal_noaspects", &bare);
}

#[test]
fn single_composite_borrowed_subject_matches_reference() {
    // Preserve the distinct legacy refusal: dated wheel storage requires its
    // explicitly attached composite provenance. Canonical storage below owns it.
    let mut legacy: Box<SingleChartData> =
        serde_json::from_value(input_value("single_natal")).expect("legacy dated chart");
    legacy.chart_type = kerykeion_core::subjects::chart_data::ChartType::Composite;
    assert_eq!(
        ReportGenerator::with_defaults(ReportModel::SingleChart(&legacy))
            .generate_report(None, None),
        Err(kerykeion_core::reports::report::table::TableError::MissingCompositeSubject)
    );
    let chart: Box<SingleChartData<AnySubject>> =
        serde_json::from_value(input_value("single_composite")).expect("canonical composite chart");
    let text = ReportGenerator::with_defaults(ReportModel::CanonicalSingleChart(&chart))
        .generate_report(None, None)
        .expect("borrowed canonical composite report");
    check("single_composite", &text);
}

#[test]
fn single_return_report_matches_reference() {
    let input = input_value("single_return");
    let chart: Box<SingleChartData<AnySubject>> =
        serde_json::from_value(input).expect("deserialize canonical return chart");
    assert_eq!(
        chart.chart_type,
        kerykeion_core::subjects::chart_data::ChartType::SingleReturnChart
    );
    let text = ReportGenerator::with_defaults(ReportModel::CanonicalSingleChart(&chart))
        .generate_report(None, None)
        .unwrap();
    check("single_return", &text);
}

#[test]
fn dual_shared_builder_retains_both_borrowed_subjects_and_catalog_metadata() {
    use kerykeion_core::reports::report::presentation::PresentationLimit;
    use kerykeion_core::sky::fixed_stars::FixedStarMetadata;
    let mut chart: Box<DualChartData> =
        serde_json::from_value(input_value("dual_synastry")).expect("owned chart");
    for (subject, name) in [
        (&mut chart.first_subject, "First synthetic slot"),
        (&mut chart.second_subject, "Second synthetic slot"),
    ] {
        let mut star = subject.sun.as_ref().expect("owned point").clone();
        star.name = name.to_owned();
        subject.fixed_stars = vec![star];
    }
    let metadata: Vec<_> = [&chart.first_subject, &chart.second_subject]
        .into_iter()
        .map(|s| FixedStarMetadata {
            name: s.fixed_stars[0].name.clone(),
            slug: "synthetic-slot".to_owned(),
            hip_number: None,
            nomenclature: None,
            magnitude: None,
            constellation: Some("Synthetic shared sky label".to_owned()),
        })
        .collect();
    let generator = ReportGenerator::with_defaults(ReportModel::DualChart(&chart));
    let legacy = generator
        .sections_with_limit(false, PresentationLimit::Unlimited)
        .unwrap();
    let linked = generator
        .with_catalog_metadata(&metadata)
        .sections_with_limit(false, PresentationLimit::Unlimited)
        .unwrap();
    assert_eq!(legacy.len(), 28);
    for index in [4, 8] {
        assert!(!legacy[index].contains("Constellation"));
        assert!(linked[index].contains("Synthetic shared sky label"));
    }
    assert!(linked[4].contains("First synthetic slot"));
    assert!(linked[8].contains("Second synthetic slot"));
    assert_eq!(&legacy[..2], &linked[..2]);
    let signed = generator
        .sections_with_limit(true, PresentationLimit::from_signed(-1))
        .unwrap();
    assert_eq!(signed.len(), 29);
    assert!(signed[28].contains("showing"));
}

#[test]
fn dual_chart_reports_match_reference() {
    for name in ["dual_synastry", "dual_transit"] {
        let chart: Box<DualChartData> =
            serde_json::from_value(input_value(name)).expect("deserialize chart");
        let text = ReportGenerator::with_defaults(ReportModel::DualChart(&chart))
            .generate_report(None, None)
            .unwrap();
        check(name, &text);
    }
    let input = input_value("dual_return");
    let chart: Box<DualChartData<AnySubject, AnySubject>> =
        serde_json::from_value(input).expect("deserialize canonical return chart");
    let text = ReportGenerator::with_defaults(ReportModel::CanonicalDualChart(&chart))
        .generate_report(None, None)
        .unwrap();
    check("dual_return", &text);
}

#[test]
fn composite_subject_report_matches_reference() {
    // The composite nests two full subjects plus its own ring: derived
    // serde moves more than a default 2 MiB test-thread stack holds in
    // debug builds, so the case runs on a roomy thread.
    std::thread::Builder::new()
        .stack_size(256 * 1024 * 1024)
        .spawn(|| {
            let input = input_value("composite_subject");
            let composite = composite_from_source(input);
            let text = ReportGenerator::with_defaults(ReportModel::Composite(&composite))
                .generate_report(None, None)
                .unwrap();
            check("composite_subject", &text);
        })
        .expect("spawn")
        .join()
        .expect("join");
}

/// Read the actual canonical composite body and both original parent owners.
/// Raw fields remain in their declared slots; no temporary dated wheel or point
/// table reconstruction substitutes for the source model.
fn composite_from_source(value: serde_json::Value) -> Box<CompositeSubject> {
    serde_json::from_value(value).expect("deserialize canonical composite")
}

#[test]
fn return_subject_report_matches_reference() {
    let return_subject = return_subject_from_model_document(&input_value("return_subject"))
        .expect("read canonical return");
    let text = ReportGenerator::with_defaults(ReportModel::Return(&return_subject))
        .generate_report(None, None)
        .unwrap();
    check("return_subject", &text);
}

#[test]
fn moon_phase_overview_report_matches_reference() {
    let overview: MoonPhaseOverview =
        serde_json::from_value(input_value("moon_overview")).expect("deserialize overview");
    let text = ReportGenerator::with_defaults(ReportModel::MoonPhaseOverview(&overview))
        .generate_report(None, None)
        .unwrap();
    check("moon_overview", &text);
}

#[test]
fn profections_report_matches_reference() {
    let profections: Profections =
        serde_json::from_value(input_value("profections")).expect("deserialize profections");
    let text = ReportGenerator::with_defaults(ReportModel::Profections(&profections))
        .generate_report(None, None)
        .unwrap();
    check("profections", &text);
}

#[test]
fn firdaria_report_matches_reference() {
    let firdaria: Firdaria =
        serde_json::from_value(input_value("firdaria")).expect("deserialize firdaria");
    let text = ReportGenerator::with_defaults(ReportModel::Firdaria(&firdaria))
        .generate_report(None, None)
        .unwrap();
    check("firdaria", &text);
}

#[test]
fn horary_report_matches_reference() {
    let indicators: HoraryIndicators =
        serde_json::from_value(input_value("horary")).expect("deserialize horary");
    let text = ReportGenerator::with_defaults(ReportModel::Horary(&indicators))
        .generate_report(None, None)
        .unwrap();
    check("horary", &text);
}

#[test]
fn receptions_report_matches_reference() {
    let receptions: MutualReceptions =
        serde_json::from_value(input_value("receptions")).expect("deserialize receptions");
    let text = ReportGenerator::with_defaults(ReportModel::Receptions(&receptions))
        .generate_report(None, None)
        .unwrap();
    check("receptions", &text);
}

#[test]
fn dominants_report_matches_reference() {
    let dominants: Dominants =
        serde_json::from_value(input_value("dominants")).expect("deserialize dominants");
    let text = ReportGenerator::with_defaults(ReportModel::Dominants(&dominants))
        .generate_report(None, None)
        .unwrap();
    check("dominants", &text);
}

#[test]
fn zodiacal_releasing_report_matches_reference() {
    let releasing: ZodiacalReleasing =
        serde_json::from_value(input_value("zodiacal_releasing")).expect("deserialize releasing");
    let text = ReportGenerator::with_defaults(ReportModel::ZodiacalReleasing(&releasing))
        .generate_report(None, None)
        .unwrap();
    check("zodiacal_releasing", &text);
}

/// Stored admission and native serialization feed the same report facts without
/// replacing either original owner. Calling title_banner separately exercises
/// the stored scalar path, rather than only the prepared-technique title path.
#[test]
fn stored_and_typed_technique_reports_keep_titles_and_sections() {
    use kerykeion_core::reports::report::presentation::PresentationLimit;

    macro_rules! compare {
        ($fixture:literal, $native:ty, $stored:ty, $variant:ident, $stored_variant:ident) => {{
            let input = input_value($fixture);
            let native: $native = serde_json::from_value(input.clone()).unwrap();
            let raw = kerykeion_core::foundation::json::Value::from_value(input);
            let stored = <$stored>::from_model_document(&raw).unwrap();
            let native = ReportGenerator::with_defaults(ReportModel::$variant(&native));
            let stored = ReportGenerator::with_defaults(ReportModel::$stored_variant(&stored));
            assert_eq!(stored.title_banner(), native.title_banner(), $fixture);
            assert_eq!(
                stored
                    .sections_with_limit(true, PresentationLimit::Unlimited)
                    .unwrap(),
                native
                    .sections_with_limit(true, PresentationLimit::Unlimited)
                    .unwrap(),
                $fixture
            );
            assert_eq!(
                stored.generate_report(None, None).unwrap(),
                native.generate_report(None, None).unwrap(),
                $fixture
            );
        }};
    }
    compare!(
        "moon_overview",
        MoonPhaseOverview,
        kerykeion_core::sky::moon_phase::StoredMoonOverviewDocument,
        MoonPhaseOverview,
        StoredMoonOverview
    );
    compare!(
        "profections",
        Profections,
        kerykeion_core::techniques::profections::StoredProfectionsDocument,
        Profections,
        StoredProfections
    );
    compare!(
        "firdaria",
        Firdaria,
        kerykeion_core::techniques::firdaria::StoredFirdariaDocument,
        Firdaria,
        StoredFirdaria
    );
    compare!(
        "horary",
        HoraryIndicators,
        kerykeion_core::analysis::horary::StoredHoraryDocument,
        Horary,
        StoredHorary
    );
    compare!(
        "dominants",
        Dominants,
        kerykeion_core::analysis::dominants::StoredDominantsDocument,
        Dominants,
        StoredDominants
    );
    compare!(
        "zodiacal_releasing",
        ZodiacalReleasing,
        kerykeion_core::techniques::zodiacal_releasing::StoredZodiacalReleasingDocument,
        ZodiacalReleasing,
        StoredZodiacalReleasing
    );
}

/// A false sect, empty text and a signed boundary age are real title values,
/// not missing metadata or a reason to infer scientific replacements.
#[test]
fn stored_technique_titles_keep_false_empty_and_exact_integer_values() {
    use kerykeion_core::foundation::json::Value;
    let firdaria =
        kerykeion_core::techniques::firdaria::StoredFirdariaDocument::from_model_document(
            &Value::from_value(serde_json::json!({"is_diurnal": "false"})),
        )
        .unwrap();
    assert!(
        ReportGenerator::with_defaults(ReportModel::StoredFirdaria(&firdaria))
            .title_banner()
            .contains("Firdaria — Night Chart")
    );

    let mut input = input_value("profections");
    input["current"]["age"] = serde_json::json!(i64::MIN);
    let profections =
        kerykeion_core::techniques::profections::StoredProfectionsDocument::from_model_document(
            &Value::from_value(input),
        )
        .unwrap();
    assert!(
        ReportGenerator::with_defaults(ReportModel::StoredProfections(&profections))
            .title_banner()
            .contains("Annual Profections — Age -9223372036854775808")
    );

    let dominants =
        kerykeion_core::analysis::dominants::StoredDominantsDocument::from_model_document(
            &Value::from_value(serde_json::json!({"strategy_name": ""})),
        )
        .unwrap();
    assert!(
        ReportGenerator::with_defaults(ReportModel::StoredDominants(&dominants))
            .title_banner()
            .contains("Chart Dominants — ")
    );

    let mut input = input_value("moon_overview");
    input["datestamp"] = serde_json::json!("");
    let moon = kerykeion_core::sky::moon_phase::StoredMoonOverviewDocument::from_model_document(
        &Value::from_value(input),
    )
    .unwrap();
    assert!(
        ReportGenerator::with_defaults(ReportModel::StoredMoonOverview(&moon))
            .title_banner()
            .contains("Moon Phase Overview — ")
    );

    // The result declaration stores unrestricted text, independently of the
    // enum accepted when selecting which lot to calculate.
    for lot in ["", "Caller supplied lot"] {
        let mut input = input_value("zodiacal_releasing");
        input["lot"] = serde_json::json!(lot);
        let releasing = kerykeion_core::techniques::zodiacal_releasing::StoredZodiacalReleasingDocument::from_model_document(
            &Value::from_value(input),
        )
        .unwrap();
        assert!(
            ReportGenerator::with_defaults(ReportModel::StoredZodiacalReleasing(&releasing))
                .title_banner()
                .contains(&format!("Zodiacal Releasing — Lot of {lot}"))
        );
    }
}

/// Wrong title-node categories must fail at actual model admission, before an
/// immutable stored document can reach the report's representation guards.
#[test]
fn stored_technique_admission_rejects_noncanonical_title_nodes() {
    macro_rules! reject {
        ($fixture:literal, $path:literal, $stored:ty) => {{
            let mut input = input_value($fixture);
            *input.pointer_mut($path).unwrap() = serde_json::json!([]);
            let raw = kerykeion_core::foundation::json::Value::from_value(input);
            assert!(<$stored>::from_model_document(&raw).is_err(), $path);
        }};
    }
    reject!(
        "moon_overview",
        "/datestamp",
        kerykeion_core::sky::moon_phase::StoredMoonOverviewDocument
    );
    reject!(
        "profections",
        "/current",
        kerykeion_core::techniques::profections::StoredProfectionsDocument
    );
    reject!(
        "profections",
        "/current/age",
        kerykeion_core::techniques::profections::StoredProfectionsDocument
    );
    reject!(
        "firdaria",
        "/is_diurnal",
        kerykeion_core::techniques::firdaria::StoredFirdariaDocument
    );
    reject!(
        "dominants",
        "/strategy_name",
        kerykeion_core::analysis::dominants::StoredDominantsDocument
    );
    reject!(
        "zodiacal_releasing",
        "/lot",
        kerykeion_core::techniques::zodiacal_releasing::StoredZodiacalReleasingDocument
    );
}

/// Actual return metadata rows are optional; Date/Time belong only to dated class.
#[test]
fn return_report_keeps_optional_rows_and_never_invents_dated_fields() {
    use kerykeion_core::reports::report::subject_sections::SubjectSection;
    let mut document = serde_json::json!({
        "name":"Owned return", "return_type":"Solar", "zodiac_type":"Tropical",
        "houses_system_identifier":"P", "houses_system_name":"Owned houses",
        "perspective_type":"Apparent Geocentric", "active_points":[],
        "houses_names_list":[], "coincident_house_cusps":[]
    });
    for house in kerykeion_core::foundation::enums::HouseName::ORDERED {
        document[house.as_str().to_lowercase()] = serde_json::json!({
            "name":house.as_str(), "quality":"Cardinal", "element":"Fire",
            "sign":"Ari", "sign_num":0, "position":0, "abs_pos":0,
            "emoji":"", "point_type":"House"
        });
    }
    let mut returning = return_subject_from_model_document(&document).unwrap();
    let data = |returned: &kerykeion_core::techniques::returns::ReturnSubject| {
        ReportGenerator::with_defaults(ReportModel::Return(returned))
            .subject_section(SubjectSection::Data, Some("Owned"))
            .unwrap()
    };
    let absent = data(&returning);
    assert!(absent.contains("Return Type"));
    assert!(absent.contains("Solar"));
    for missing in [
        "City",
        "Nation",
        "Latitude",
        "Longitude",
        "Timezone",
        "Day of Week",
        "ISO Local Datetime",
        "Julian Day",
        "| Date ",
        "| Time ",
    ] {
        assert!(!absent.contains(missing), "{missing}: {absent}");
    }
    returning.subject.metadata.city = Some("Owned city".into());
    returning.subject.metadata.lat = Some(0.0);
    returning.subject.metadata.lng = Some(0.0);
    returning.subject.metadata.julian_day = Some(0.0);
    returning.subject.metadata.iso_formatted_local_datetime = Some("ownedT12:34Z".into());
    let present = data(&returning);
    for field in [
        "Owned city",
        "Latitude",
        "Longitude",
        "0.0000°",
        "Julian Day",
        "0.000000",
        "ownedT12:34Z",
    ] {
        assert!(present.contains(field), "{field}: {present}");
    }
    for absent in ["| Date ", "| Time ", "Nation", "Timezone"] {
        assert!(!present.contains(absent), "{absent}: {present}");
    }
}

/// Stored metadata uses the same declared integer/float grammar as other models.
#[test]
fn stored_fixed_star_metadata_admits_schema_numeric_fields() {
    use kerykeion_core::sky::fixed_stars::FixedStarMetadata;
    use serde_json::json;
    for (hip, magnitude, expected_hip, expected_magnitude) in [
        (
            json!("2147483648"),
            json!(" -1.25 "),
            2_147_483_648_i64,
            -1.25,
        ),
        (json!(true), json!(false), 1, 0.0),
        (json!(1.0), json!(true), 1, 1.0),
        (json!(i64::MIN), json!(-2), i64::MIN, -2.0),
        (json!(i64::MAX), json!(2.5), i64::MAX, 2.5),
        (
            json!("9007199254740993"),
            json!("1_2.5"),
            9_007_199_254_740_993,
            12.5,
        ),
    ] {
        let metadata: FixedStarMetadata = serde_json::from_value(json!({
            "name":"1.0", "slug":"caller supplied slug", "hip_number":hip,
            "magnitude":magnitude, "nomenclature":"12", "constellation":"free sky label"
        }))
        .expect("Source-positive stored metadata");
        let serialized = serde_json::to_value(&metadata).unwrap();
        assert_eq!(serialized["hip_number"], json!(expected_hip));
        assert_eq!(metadata.magnitude, Some(expected_magnitude));
        assert_eq!(metadata.name, "1.0");
        assert_eq!(metadata.slug, "caller supplied slug");
        assert_eq!(metadata.nomenclature.as_deref(), Some("12"));
        assert_eq!(metadata.constellation.as_deref(), Some("free sky label"));
        assert_eq!(
            serde_json::from_value::<FixedStarMetadata>(serialized).unwrap(),
            metadata
        );
    }
    // The catalog-producing API keeps its checked original backend ID type.
    let produced = FixedStarMetadata::new("Owned star", Some(i32::MAX), None, Some(-1.25));
    assert_eq!(produced.slug, "Owned_star");
    assert_eq!(
        serde_json::to_value(&produced).unwrap()["hip_number"],
        json!(i32::MAX)
    );
    assert_eq!(produced.magnitude, Some(-1.25));
}

/// Optional null/defaults and required text retain the original declaration.
#[test]
fn stored_fixed_star_metadata_keeps_null_defaults_and_checked_errors() {
    use kerykeion_core::sky::fixed_stars::FixedStarMetadata;
    use serde_json::{Value, json};
    let absent: FixedStarMetadata = serde_json::from_value(json!({"name":"", "slug":""})).unwrap();
    assert!(absent.hip_number.is_none());
    assert!(absent.nomenclature.is_none());
    assert!(absent.magnitude.is_none());
    assert!(absent.constellation.is_none());
    let nulls: FixedStarMetadata = serde_json::from_value(json!({
        "name":"", "slug":"", "hip_number":null, "nomenclature":null,
        "magnitude":null, "constellation":null
    }))
    .unwrap();
    assert_eq!(nulls, absent);
    for field in ["name", "slug"] {
        let mut missing = json!({"name":"Owned", "slug":"Owned"});
        missing.as_object_mut().unwrap().remove(field);
        let error = serde_json::from_value::<FixedStarMetadata>(missing).unwrap_err();
        assert!(error.to_string().contains(field));
        for invalid in [Value::Null, json!(1), json!(true), json!([])] {
            let mut document = json!({"name":"Owned", "slug":"Owned"});
            document[field] = invalid;
            assert!(serde_json::from_value::<FixedStarMetadata>(document).is_err());
        }
    }
    for (field, invalid) in [
        ("hip_number", json!("not an integer")),
        ("hip_number", json!("1.25")),
        ("hip_number", json!(1.25)),
        ("hip_number", json!([])),
        ("magnitude", json!("not a number")),
        ("magnitude", json!([])),
        ("magnitude", json!({})),
        ("nomenclature", json!(1)),
        ("constellation", json!(false)),
    ] {
        let mut document = json!({"name":"Owned", "slug":"Owned"});
        document[field] = invalid;
        assert!(
            serde_json::from_value::<FixedStarMetadata>(document).is_err(),
            "{field}"
        );
    }
    for value in [json!(u64::MAX), json!("9223372036854775808")] {
        let error = serde_json::from_value::<FixedStarMetadata>(json!({
            "name":"Owned", "slug":"Owned", "hip_number":value
        }))
        .unwrap_err();
        assert!(
            error
                .to_string()
                .contains("model integer outside native i64 capacity")
        );
    }
    assert!(serde_json::from_value::<Vec<FixedStarMetadata>>(Value::Null).is_err());
    assert!(
        serde_json::from_value::<Vec<FixedStarMetadata>>(json!([]))
            .unwrap()
            .is_empty()
    );
}

/// Actual catalog lookup and report consumers borrow the directly admitted rows.
#[test]
fn stored_fixed_star_metadata_collection_reaches_catalog_and_report() {
    use kerykeion_core::reports::report::subject_sections::SubjectSection;
    use kerykeion_core::sky::fixed_stars::{FixedStarMetadata, catalog_lookup_sets, find_star};
    use serde_json::json;
    let numeric = json!([
        {"name":"Owned catalog star", "slug":"Owned_catalog_star", "hip_number":9007199254740993_i64,
            "nomenclature":"owned designation", "magnitude":-1.25, "constellation":"Owned sky label"},
        {"name":"Other catalog star", "slug":"Other_catalog_star", "hip_number":i64::MIN,
            "magnitude":2.5}
    ]);
    let mut raw = numeric.clone();
    raw[0]["hip_number"] = json!("9007199254740993");
    raw[0]["magnitude"] = json!(" -1.25 ");
    raw[1]["hip_number"] = json!(i64::MIN.to_string());
    raw[1]["magnitude"] = json!("2.5");
    let actual: Vec<FixedStarMetadata> =
        serde_json::from_value(raw).expect("actual stored catalog");
    let expected: Vec<FixedStarMetadata> = serde_json::from_value(numeric).unwrap();
    assert_eq!(actual, expected);
    assert_eq!(
        serde_json::to_value(&actual).unwrap()[0]["hip_number"],
        json!(9007199254740993_i64)
    );
    assert!(std::ptr::eq(
        find_star(&actual, "owned-catalog-star").unwrap(),
        &actual[0]
    ));
    assert_eq!(catalog_lookup_sets(&actual), catalog_lookup_sets(&expected));
    // Reuse a retained subject's existing point: no position is calculated.
    let mut subject: Box<Subject> =
        serde_json::from_value(input_value("subject_enriched")).unwrap();
    let mut star = subject.sun.as_ref().unwrap().clone();
    star.name = actual[0].name.clone();
    subject.fixed_stars = vec![star];
    let render = |metadata: &[FixedStarMetadata]| {
        ReportGenerator::with_defaults(ReportModel::Subject(subject.as_ref()))
            .with_catalog_metadata(metadata)
            .subject_section(SubjectSection::Stars, Some("Owned stars"))
            .unwrap()
    };
    let text = render(&actual);
    assert_eq!(text, render(&expected));
    assert!(text.contains("Owned catalog star"));
    assert!(text.contains("Owned sky label"));
    assert!(!render(&[]).contains("Constellation"));
}
