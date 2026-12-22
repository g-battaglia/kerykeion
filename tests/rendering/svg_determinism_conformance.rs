//! Snapshot-nondeterminism classification for SVG renders.
//!
//! The pin renders through CPython `dict`s (insertion-ordered) while the
//! Rust drawer stages template values in `HashMap`s, so this suite pins
//! the classification that snapshot bytes never depend on map iteration
//! order, wall-clock reads or RNG draws:
//!
//! - every `HashMap` /
//!   `HashSet` iteration on the render paths is insert-only into a
//!   template-lookup table (`charts.rs` dual/single color arms,
//!   `dual_classic_wheel_values` merges) or a `contains` membership probe
//!   (`info_rows.rs` lunar-label dedup, `aspect_grids.rs` pair lookups,
//!   `side_grids.rs` dedup sets); final emission order comes from the
//!   template scan (`substitute_template` looks keys up) and from ordered
//!   `Vec` loops. `report.rs` / `context.rs` hold no maps or sets at all.
//!   No render path reads a clock or an RNG.
//! - evidence: every drawer shape below renders byte-identically across
//!   two fresh drawer instances built from freshly deserialized subjects
//!   (no backend needed; `validation/references/reference-chartdata/`).
//!
//! A same-process double render shares the process `HashMap` seed, so the
//! identity proofs below complement — rather than replace — the audit:
//! the audit is what rules out order-dependence, the tests prove the
//! emitters are pure functions of their inputs.

use std::collections::HashMap;
use std::path::PathBuf;

use kerykeion_core::foundation::models::Subject;
use kerykeion_core::rendering::charts::{
    ChartDrawer, ChartDrawerOptions, ChartStyle, SvgRenderOptions,
};
use kerykeion_core::subjects::chart_data::{
    ChartData, ChartType, DualChartData, ElementDistribution, QualityDistribution, SingleChartData,
};

fn workspace() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).to_owned()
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

fn single_data() -> ChartData {
    let subject = load_subject();
    let (elements, qualities) = empty_distributions();
    ChartData::Single(Box::new(SingleChartData {
        chart_type: ChartType::Natal,
        subject,
        aspects: Vec::new(),
        element_distribution: elements,
        quality_distribution: qualities,
        angularities: Vec::new(),
        stelliums: Vec::new(),
        active_points: Vec::new(),
        active_aspects: Vec::new(),
        single_return_type: None,
        composite_info: None,
    }))
}

fn dual_data() -> ChartData {
    let mut first = load_subject();
    first.name = "First".to_owned();
    let mut second = load_subject();
    second.name = "Second".to_owned();
    let (elements, qualities) = empty_distributions();
    ChartData::Dual(Box::new(DualChartData {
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
        active_points: Vec::new(),
        active_aspects: Vec::new(),
    }))
}

fn render(data: &ChartData, style: ChartStyle, options: &SvgRenderOptions) -> String {
    let drawer = ChartDrawer::with_options(
        data,
        ChartDrawerOptions {
            style,
            ..Default::default()
        },
    )
    .unwrap();
    let render_options = SvgRenderOptions {
        minify: options.minify,
        remove_css_variables: options.remove_css_variables,
        custom_title: options.custom_title.clone(),
        style: options.style,
        show_zodiac_background_ring: options.show_zodiac_background_ring,
        glyph_size: options.glyph_size,
    };
    drawer.render_with_options(&render_options).unwrap().svg
}

fn plain_options() -> SvgRenderOptions {
    SvgRenderOptions {
        minify: false,
        ..Default::default()
    }
}

/// Fresh instances over freshly deserialized inputs render identically.
#[test]
fn single_classic_rerender_identical() {
    let options = plain_options();
    let first = render(&single_data(), ChartStyle::Classic, &options);
    let second = render(&single_data(), ChartStyle::Classic, &options);
    assert!(!first.is_empty(), "render must produce a document");
    assert_eq!(
        first, second,
        "classic single render must be a pure function"
    );
}

#[test]
fn single_modern_rerender_identical() {
    let options = plain_options();
    let first = render(&single_data(), ChartStyle::Modern, &options);
    let second = render(&single_data(), ChartStyle::Modern, &options);
    assert!(!first.is_empty(), "render must produce a document");
    assert_eq!(
        first, second,
        "modern single render must be a pure function"
    );
}

#[test]
fn dual_synastry_rerender_identical() {
    for style in [ChartStyle::Classic, ChartStyle::Modern] {
        let options = plain_options();
        let first = render(&dual_data(), style, &options);
        let second = render(&dual_data(), style, &options);
        assert!(!first.is_empty(), "render must produce a document");
        assert_eq!(
            first, second,
            "synastry render must be a pure function ({style:?})"
        );
    }
}

/// Post-processing (minify, CSS inlining) is deterministic too.
#[test]
fn post_processed_rerender_identical() {
    for options in [
        SvgRenderOptions {
            minify: true,
            ..Default::default()
        },
        SvgRenderOptions {
            remove_css_variables: true,
            ..Default::default()
        },
    ] {
        let first = render(&single_data(), ChartStyle::Classic, &options);
        let second = render(&single_data(), ChartStyle::Classic, &options);
        assert_eq!(
            first, second,
            "post-processed render must be a pure function"
        );
    }
}
