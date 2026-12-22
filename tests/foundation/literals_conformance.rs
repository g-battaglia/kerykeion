//! Literal tables and language coverage vs pinned Python.
//!
//! Inputs: owned fixtures in `validation/references/reference-literals/` (every public
//! string `Literal` alias of Kerykeion 6.0.3 `schemas/literals.py` in source
//! order, the pin's own non-string exclusions, and the ten-language
//! `LANGUAGE_SETTINGS` leaf inventory; AST-extracted from `git show` blobs
//! and cross-checked at dump time against `typing.get_args` over the same
//! blobs — provenance in `provenance.json`; see
//! `tools/reference/dump_literals_reference.py`). Every value compares exact
//! (zero allowances).
//!
//! Documented adaptations (recorded, not hidden): the pin's `info literals`
//! rule drops non-string aliases (`SIGN_CODES`, `SignNumbers`,
//! `HouseNumbers`), and so does `LITERAL_TABLES`; the int ranges stay
//! covered by `Sign::ORDERED` (12 codes, `0..12` index domain) and
//! `HouseName::from_number` (`1..=12`). Typed enums reproduce every table
//! through the same `parse`/`as_str` (or serde) spellings the validators
//! and serializers consume, so the report cannot drift from what the code
//! accepts.

use std::collections::HashSet;
use std::path::PathBuf;

use kerykeion_core::analysis::aspects::{AspectMovement, is_known_aspect_name};
use kerykeion_core::analysis::dominants::DominantMethod;
use kerykeion_core::analysis::relationship::RelationshipScoreDescription;
use kerykeion_core::configuration::translations::{
    ALL_LANGUAGES, ChartLanguage, KNOWN_LEAF_KEYS, lookup,
};
use kerykeion_core::foundation::enums::{Element, HouseName, Quality, Sign, ZodiacType};
use kerykeion_core::foundation::points::{
    AstrologicalPoint, LunarPhaseEmoji, LunarPhaseName, LunarPhaseStage, MotionState, PointType,
};
use kerykeion_core::foundation::systems::{HouseSystem, Perspective, SiderealMode};
use kerykeion_core::rendering::chart_assets::ChartThemeName;
use kerykeion_core::rendering::charts::{ChartStyle, GlyphSize};
use kerykeion_core::sky::phenomena::SolarPhase;
use kerykeion_core::sky::planetary_nodes::ApsisKind;
use kerykeion_core::sky::void_of_course::{VocAspect, VocPlanet};
use kerykeion_core::subjects::chart_data::ChartType;
use kerykeion_core::subjects::composite::{
    CompositeChartType, CompositeHouseAnchor, CompositeHouseFrame,
};
use kerykeion_core::techniques::returns::ReturnType;
use serde::Serialize;
use serde::de::DeserializeOwned;

fn workspace() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).to_owned()
}

fn cases() -> serde_json::Value {
    let text = std::fs::read_to_string(
        workspace().join("validation/references/reference-literals/cases.json"),
    )
    .unwrap();
    serde_json::from_str(&text).unwrap()
}

/// Reference values for one literal alias, in pin source order.
fn table<'c>(cases: &'c serde_json::Value, alias: &str) -> Vec<&'c str> {
    let case = cases
        .as_array()
        .unwrap()
        .iter()
        .find(|case| case["kind"] == "table" && case["payload"]["alias"] == alias)
        .unwrap_or_else(|| panic!("missing table case for {alias}"));
    case["expected"]["values"]
        .as_array()
        .unwrap()
        .iter()
        .map(|value| value.as_str().unwrap())
        .collect()
}

/// Serde spelling round trip (`"retrograde"` ↔ `MotionState::Retrograde`).
fn serde_round_trip<T>(value: &str)
where
    T: Serialize + DeserializeOwned + PartialEq + std::fmt::Debug,
{
    let quoted = format!("\"{value}\"");
    let parsed: T = serde_json::from_str(&quoted).unwrap_or_else(|_| panic!("parse {value}"));
    assert_eq!(serde_json::to_string(&parsed).unwrap(), quoted, "{value}");
}

#[test]
fn language_coverage_complete() {
    let cases = cases();
    let case = cases
        .as_array()
        .unwrap()
        .iter()
        .find(|case| case["name"] == "coverage.language-keys")
        .expect("coverage case");
    let expected = &case["expected"];
    let mut languages: Vec<&str> = expected["languages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|lang| lang.as_str().unwrap())
        .collect();
    languages.sort_unstable();
    let mut shipped: Vec<&str> = ALL_LANGUAGES
        .iter()
        .map(|language| language.as_code())
        .collect();
    shipped.sort_unstable();
    assert_eq!(languages, shipped, "ten shipped languages");
    let reference_keys: HashSet<&str> = expected["leaf_keys"]
        .as_array()
        .unwrap()
        .iter()
        .map(|key| key.as_str().unwrap())
        .collect();
    assert_eq!(KNOWN_LEAF_KEYS.len(), 214);
    assert_eq!(
        KNOWN_LEAF_KEYS.iter().copied().collect::<HashSet<_>>(),
        reference_keys,
        "Rust leaf-key set matches the pin"
    );
    // Every shipped leaf resolves in every language: 10 x 214 lookups.
    let mut found = 0;
    for language in ALL_LANGUAGES {
        for key in KNOWN_LEAF_KEYS {
            assert!(
                lookup(language, key).is_some(),
                "{key} missing in {}",
                language.as_code()
            );
            found += 1;
        }
    }
    assert_eq!(found, 2140);
    let counts = expected["leaves_per_language"].as_object().unwrap();
    assert_eq!(counts.len(), 10);
    for language in ALL_LANGUAGES {
        assert_eq!(counts[language.as_code()].as_u64(), Some(214));
    }
}

#[test]
fn zodiac_sign_element_quality_match() {
    let cases = cases();
    for value in table(&cases, "ZodiacType") {
        assert_eq!(ZodiacType::parse(value).unwrap().as_str(), value);
    }
    assert_eq!(
        Sign::ORDERED
            .iter()
            .map(|sign| sign.code())
            .collect::<Vec<_>>(),
        table(&cases, "Sign"),
        "sign codes in zodiacal order"
    );
    assert_eq!(
        Sign::ORDERED
            .iter()
            .map(|sign| sign.emoji())
            .collect::<Vec<_>>(),
        table(&cases, "SignsEmoji"),
        "sign emoji ride the same order"
    );
    for value in table(&cases, "Element") {
        serde_round_trip::<Element>(value);
    }
    for value in table(&cases, "Quality") {
        serde_round_trip::<Quality>(value);
    }
}

#[test]
fn houses_and_points_match() {
    let cases = cases();
    assert_eq!(
        HouseName::ORDERED
            .iter()
            .map(|house| house.as_str())
            .collect::<Vec<_>>(),
        table(&cases, "Houses"),
    );
    assert_eq!(
        AstrologicalPoint::ALL_NAMES.to_vec(),
        table(&cases, "AstrologicalPoint"),
        "point names in source order"
    );
    for value in table(&cases, "AstrologicalPoint") {
        let point: AstrologicalPoint = value.parse().unwrap();
        assert_eq!(point.as_str(), value);
    }
    for value in table(&cases, "ClassicalPlanet") {
        let point: AstrologicalPoint = value.parse().unwrap();
        assert_eq!(point.as_str(), value);
    }
    for value in table(&cases, "PointType") {
        serde_round_trip::<PointType>(value);
    }
    for value in table(&cases, "MotionState") {
        serde_round_trip::<MotionState>(value);
    }
    for value in table(&cases, "AspectMovementType") {
        serde_round_trip::<AspectMovement>(value);
        assert_eq!(AspectMovement::Applying.as_str(), "Applying");
    }
    for value in table(&cases, "AspectName") {
        assert!(is_known_aspect_name(value), "{value}");
    }
}

#[test]
fn chart_vocabularies_match() {
    let cases = cases();
    assert_eq!(
        ChartType::ALL
            .iter()
            .map(|chart| chart.as_str())
            .collect::<Vec<_>>(),
        table(&cases, "ChartType"),
    );
    for value in table(&cases, "ChartType") {
        assert_eq!(ChartType::parse(value).unwrap().as_str(), value);
    }
    assert_eq!(
        ChartThemeName::ALL
            .iter()
            .map(|theme| theme.as_str())
            .collect::<Vec<_>>(),
        table(&cases, "KerykeionChartTheme"),
    );
    for value in table(&cases, "KerykeionChartTheme") {
        assert_eq!(ChartThemeName::parse(value).unwrap().as_str(), value);
    }
    for value in table(&cases, "KerykeionChartStyle") {
        assert_eq!(ChartStyle::parse(value).unwrap().as_str(), value);
    }
    for value in table(&cases, "KerykeionGlyphSize") {
        assert_eq!(GlyphSize::parse(value).unwrap().as_str(), value);
    }
    assert_eq!(
        ALL_LANGUAGES
            .iter()
            .map(|language| language.as_code())
            .collect::<Vec<_>>(),
        table(&cases, "KerykeionChartLanguage"),
    );
    for value in table(&cases, "KerykeionChartLanguage") {
        let language: ChartLanguage = value.parse().unwrap();
        assert_eq!(language.as_code(), value);
    }
    for value in table(&cases, "LunarPhaseName") {
        serde_round_trip::<LunarPhaseName>(value);
    }
    for value in table(&cases, "LunarPhaseEmoji") {
        serde_round_trip::<LunarPhaseEmoji>(value);
    }
    for value in table(&cases, "LunarPhaseStage") {
        serde_round_trip::<LunarPhaseStage>(value);
    }
    for value in table(&cases, "RelationshipScoreDescription") {
        serde_round_trip::<RelationshipScoreDescription>(value);
    }
}

#[test]
fn engine_vocabularies_match() {
    let cases = cases();
    assert_eq!(
        SiderealMode::ALL
            .iter()
            .map(|mode| mode.as_str())
            .collect::<Vec<_>>(),
        table(&cases, "SiderealMode"),
        "47 named modes plus USER in declaration order"
    );
    for value in table(&cases, "SiderealMode") {
        assert_eq!(SiderealMode::parse(value).unwrap().as_str(), value);
    }
    assert_eq!(SiderealMode::ALL.len(), 48);
    // Single-character house identifiers, case-sensitive (`I` vs `i`).
    let want = table(&cases, "HousesSystemIdentifier");
    assert_eq!(want.len(), 23);
    for value in &want {
        let mut chars = value.chars();
        assert_eq!(value.chars().count(), 1, "{value}");
        let system = HouseSystem::from_code(chars.next().unwrap()).unwrap();
        assert_eq!(system.code().to_string(), *value);
    }
    for value in table(&cases, "PerspectiveType") {
        assert_eq!(Perspective::parse(value).unwrap().as_str(), value);
    }
    for value in table(&cases, "ReturnType") {
        assert_eq!(ReturnType::parse(value).unwrap().as_str(), value);
    }
    for value in table(&cases, "DominantMethod") {
        assert_eq!(DominantMethod::parse(value).unwrap().as_str(), value);
    }
    for value in table(&cases, "SolarPhase") {
        serde_round_trip::<SolarPhase>(value);
    }
    for value in table(&cases, "ApsisKind") {
        serde_round_trip::<ApsisKind>(value);
    }
    assert_eq!(
        [
            CompositeChartType::Midpoint.as_str(),
            CompositeChartType::Davison.as_str()
        ]
        .to_vec(),
        table(&cases, "CompositeChartType"),
    );
    for value in table(&cases, "CompositeHouseAnchor") {
        assert_eq!(CompositeHouseAnchor::parse(value).unwrap().as_str(), value);
    }
    for value in table(&cases, "CompositeHouseFrame") {
        assert_eq!(CompositeHouseFrame::parse(value).unwrap().as_str(), value);
    }
    assert_eq!(
        VocPlanet::ORDERED
            .iter()
            .map(|body| body.name())
            .collect::<Vec<_>>(),
        table(&cases, "VocTargetPlanet"),
        "the six classical targets in source order"
    );
    assert_eq!(
        VocAspect::ORDERED
            .iter()
            .map(|aspect| aspect.name())
            .collect::<Vec<_>>(),
        table(&cases, "VocAspectName"),
    );
    for value in table(&cases, "VocAspectName") {
        serde_round_trip::<VocAspect>(value);
    }
}

/// `ZodiacSignModel` rows, key order and round trip.
///
/// Expected rows are the pinned `_ZODIAC_SIGNS` table (`utilities/core.py`
/// at the pin): codes, qualities, elements, glyphs (variation selectors
/// included) and sign numbers. Field order matches the pin (`sign`,
/// `quality`, `element`, `emoji`, `sign_num`).
#[test]
fn zodiac_sign_table_matches_pin() {
    use kerykeion_core::foundation::enums::ZodiacSign;

    let expected: [(Sign, Quality, Element, &str, u8); 12] = [
        (Sign::Ari, Quality::Cardinal, Element::Fire, "♈️", 0),
        (Sign::Tau, Quality::Fixed, Element::Earth, "♉️", 1),
        (Sign::Gem, Quality::Mutable, Element::Air, "♊️", 2),
        (Sign::Can, Quality::Cardinal, Element::Water, "♋️", 3),
        (Sign::Leo, Quality::Fixed, Element::Fire, "♌️", 4),
        (Sign::Vir, Quality::Mutable, Element::Earth, "♍️", 5),
        (Sign::Lib, Quality::Cardinal, Element::Air, "♎️", 6),
        (Sign::Sco, Quality::Fixed, Element::Water, "♏️", 7),
        (Sign::Sag, Quality::Mutable, Element::Fire, "♐️", 8),
        (Sign::Cap, Quality::Cardinal, Element::Earth, "♑️", 9),
        (Sign::Aqu, Quality::Fixed, Element::Air, "♒️", 10),
        (Sign::Pis, Quality::Mutable, Element::Water, "♓️", 11),
    ];
    let table = ZodiacSign::table();
    assert_eq!(table.len(), 12);
    for (row, (sign, quality, element, emoji, sign_num)) in table.iter().zip(expected.iter()) {
        assert_eq!(row.sign, *sign);
        assert_eq!(row.quality, *quality);
        assert_eq!(row.element, *element);
        assert_eq!(row.emoji, (*emoji).to_owned());
        assert_eq!(row.sign_num, *sign_num);
        assert_eq!(row, &row.sign.zodiac_sign(), "Sign::zodiac_sign agrees");
        // Serde round trip through the pinned key order.
        let json = serde_json::to_string(row).unwrap();
        let back: ZodiacSign = serde_json::from_str(&json).unwrap();
        assert_eq!(&back, row);
    }
    // Pin-exact key order on the first and last rows.
    assert_eq!(
        serde_json::to_string(&table[0]).unwrap(),
        "{\"sign\":\"Ari\",\"quality\":\"Cardinal\",\"element\":\"Fire\",\"emoji\":\"♈️\",\"sign_num\":0}"
    );
    assert_eq!(
        serde_json::to_string(&table[11]).unwrap(),
        "{\"sign\":\"Pis\",\"quality\":\"Mutable\",\"element\":\"Water\",\"emoji\":\"♓️\",\"sign_num\":11}"
    );
    // The wired consumer stamps the same record: 280.81° is Capricorn.
    let point = kerykeion_core::foundation::angles::point_from_degree(
        280.81,
        "P",
        PointType::AstrologicalPoint,
    )
    .unwrap();
    assert_eq!(point.sign, Sign::Cap);
    assert_eq!(point.sign_num, 9);
    assert_eq!(point.quality, Quality::Cardinal);
    assert_eq!(point.element, Element::Earth);
    assert_eq!(point.emoji, "♑️");
}
