//! Template-substitution generation guarantees vs the pin.
//!
//! The `ChartDrawer` render paths substitute the shipped XML templates with
//! stdlib `string.Template.substitute` (`kerykeion/charts/drawer.py` at
//! `f7608a1`). Inputs: `validation/references/reference-svg-template-substitution/`
//! (stdlib behavior, no backend; see
//! `tools/reference/dump_svg_template_substitution_reference.py`).
//!
//! Success arms compare byte-exact (zero allowances) — including non-ASCII
//! preservation (the em-dash in the shipped template comments) and the ASCII
//! identifier grammar. Error arms carry the pinned `KeyError`/`ValueError`
//! texts, projected by the shared checked owner. Missing and malformed tokens
//! stop substitution in original token order; there is no legacy fallback.
//!
//! A document-level arm renders full classic + modern charts from
//! `validation/references/reference-chartdata/first_subject.json` (no backend) and
//! asserts the drawer-side guarantees the parsers rely on: the template
//! em-dash survives substitution byte-identical, no `$identifier`
//! placeholder survives, and the `kr:node` vocabulary is present.

use std::collections::HashMap;
use std::path::PathBuf;

use kerykeion_core::foundation::models::Subject;
use kerykeion_core::rendering::charts::{
    ChartDrawer, ChartDrawerOptions, ChartStyle, SvgRenderOptions, substitute_template,
};
use kerykeion_core::subjects::chart_data::{
    ChartData, ChartType, DualChartData, ElementDistribution, QualityDistribution, SingleChartData,
};

fn workspace() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).to_owned()
}

fn ref_cases() -> serde_json::Value {
    let text = std::fs::read_to_string(
        workspace().join("validation/references/reference-svg-template-substitution/cases.json"),
    )
    .unwrap();
    serde_json::from_str(&text).unwrap()
}

fn values_of(case: &serde_json::Value) -> HashMap<String, String> {
    case["values"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| (k.clone(), v.as_str().unwrap().to_owned()))
        .collect()
}

#[test]
fn substitution_success_arms_match_stdlib() {
    let cases = ref_cases();
    for case in cases["success"].as_array().unwrap() {
        let template = case["template"].as_str().unwrap();
        let actual = substitute_template(template, &values_of(case)).unwrap();
        let expected = case["expected"].as_str().unwrap();
        assert_eq!(actual, expected, "template {template:?}");
    }
}

#[test]
fn substitution_error_arms_preserve_canonical_errors() {
    let cases = ref_cases();
    for case in cases["errors"].as_array().unwrap() {
        let template = case["template"].as_str().unwrap();
        let actual = substitute_template(template, &values_of(case)).unwrap_err();
        let expected = case["python_error"].as_str().unwrap();
        let kind = match actual {
            kerykeion_core::rendering::aspect_grids::AspectListError::TemplateKey(_) => "KeyError",
            kerykeion_core::rendering::aspect_grids::AspectListError::TemplateInvalid {
                ..
            } => "ValueError",
            _ => panic!("unexpected substitution error for {template:?}: {actual}"),
        };
        assert_eq!(
            format!("{kind}: {actual}"),
            expected,
            "template {template:?}"
        );
    }
}

fn load_subject() -> Subject {
    let text = std::fs::read_to_string(
        workspace().join("validation/references/reference-chartdata/first_subject.json"),
    )
    .unwrap();
    serde_json::from_str(&text).unwrap()
}

fn empty_distributions() -> (ElementDistribution, QualityDistribution) {
    let totals: HashMap<String, f64> = HashMap::new();
    (
        ElementDistribution::from_totals(&totals).unwrap(),
        QualityDistribution::from_totals(&totals).unwrap(),
    )
}

fn render_single(style: ChartStyle) -> String {
    let (elements, qualities) = empty_distributions();
    let subject = load_subject();
    let active_points = subject
        .active_points
        .iter()
        .map(|point| point.as_str().to_owned())
        .collect();
    let data = ChartData::Single(Box::new(SingleChartData {
        chart_type: ChartType::Natal,
        subject,
        aspects: Vec::new(),
        element_distribution: elements,
        quality_distribution: qualities,
        angularities: Vec::new(),
        stelliums: Vec::new(),
        active_points,
        active_aspects: Vec::new(),
        single_return_type: None,
        composite_info: None,
    }));
    let drawer = ChartDrawer::with_options(
        &data,
        ChartDrawerOptions {
            style,
            ..Default::default()
        },
    )
    .unwrap();
    drawer
        .render_with_options(&SvgRenderOptions::default())
        .unwrap()
        .svg
}

fn render_dual() -> String {
    let mut first = load_subject();
    first.name = "First".to_owned();
    let mut second = load_subject();
    second.name = "Second".to_owned();
    let (elements, qualities) = empty_distributions();
    let active_points = first
        .active_points
        .iter()
        .map(|point| point.as_str().to_owned())
        .collect();
    let data = ChartData::Dual(Box::new(DualChartData {
        chart_type: ChartType::Synastry,
        first_subject: first,
        second_subject: second,
        second_return_type: None,
        first_return_type: None,
        aspects: Vec::new(),
        element_distribution: elements,
        quality_distribution: qualities,
        first_subject_angularities: Vec::new(),
        first_subject_stelliums: Vec::new(),
        second_subject_angularities: Vec::new(),
        second_subject_stelliums: Vec::new(),
        house_comparison: None,
        relationship_score: None,
        active_points,
        active_aspects: Vec::new(),
    }));
    let drawer = ChartDrawer::with_options(
        &data,
        ChartDrawerOptions {
            style: ChartStyle::Classic,
            ..Default::default()
        },
    )
    .unwrap();
    drawer
        .render_with_options(&SvgRenderOptions::default())
        .unwrap()
        .svg
}

/// User-controlled text reaches the document escaped exactly like the pin:
///
/// `escape_svg_text` outputs are byte-exact vs the pin helper, and a full
/// render of an adversarially named subject carries the escaped name while
/// the raw markup never appears.
#[test]
fn user_text_is_escaped_on_write_like_the_pin() {
    use kerykeion_core::rendering::charts::escape_svg_text;
    let cases = ref_cases();
    for case in cases["escape"].as_array().unwrap() {
        let input = case["input"].as_str().unwrap();
        let actual = escape_svg_text(input);
        assert_eq!(
            actual,
            case["expected"].as_str().unwrap(),
            "input {input:?}"
        );
    }

    let adversarial = "<script>alert(1)</script> & \"quoted\"";
    let mut subject = load_subject();
    subject.name = adversarial.to_owned();
    let (elements, qualities) = empty_distributions();
    let active_points = subject
        .active_points
        .iter()
        .map(|point| point.as_str().to_owned())
        .collect();
    let data = ChartData::Single(Box::new(SingleChartData {
        chart_type: ChartType::Natal,
        subject,
        aspects: Vec::new(),
        element_distribution: elements,
        quality_distribution: qualities,
        angularities: Vec::new(),
        stelliums: Vec::new(),
        active_points,
        active_aspects: Vec::new(),
        single_return_type: None,
        composite_info: None,
    }));
    let drawer = ChartDrawer::with_options(
        &data,
        ChartDrawerOptions {
            style: ChartStyle::Classic,
            ..Default::default()
        },
    )
    .unwrap();
    let svg = drawer
        .render_with_options(&SvgRenderOptions::default())
        .unwrap()
        .svg;
    let escaped = escape_svg_text(adversarial);
    assert!(
        svg.contains(&escaped),
        "render must carry the escaped name, missing {escaped:?}"
    );
    assert!(
        !svg.contains(adversarial),
        "render must never carry raw user markup"
    );
}
#[test]
fn full_renders_keep_template_bytes_and_resolve_every_placeholder() {
    for (label, svg) in [
        ("classic", render_single(ChartStyle::Classic)),
        ("modern", render_single(ChartStyle::Modern)),
        ("dual", render_dual()),
    ] {
        assert!(
            svg.contains('—'),
            "{label}: template em-dash must survive substitution"
        );
        assert!(
            !svg.contains('\u{FFFD}'),
            "{label}: no replacement characters allowed"
        );
        for token in ["$full_wheel", "$background_circle", "${", "$name"] {
            assert!(
                !svg.contains(token),
                "{label}: placeholder remnant {token:?} in output"
            );
        }
        for node in ["ChartPoint", "ZodiacSign", "HouseSector"] {
            // Post-processing normalizes quotes to single (pin `replace`
            // arm), so either quote style counts.
            assert!(
                svg.contains(&format!("kr:node=\"{node}\""))
                    || svg.contains(&format!("kr:node='{node}'")),
                "{label}: missing kr:node {node}"
            );
        }
        // Viewport units survive substitution: the root keeps the template's
        // presence of width, height and viewBox attributes.
        let start = svg
            .find("<svg")
            .unwrap_or_else(|| panic!("{label}: no svg root"));
        let root = &svg[start..start + svg[start..].find('>').unwrap_or(0)];
        for attr in ["width=", "height=", "viewBox="] {
            assert!(root.contains(attr), "{label}: root missing {attr}");
        }
    }
}
