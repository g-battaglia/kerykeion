//! Full-output wiring proof over the real chart-data factories.
//!
//! Every chart kind the drawer accepts (Natal, Composite, SingleReturnChart,
//! Transit, Synastry, Progression, DualReturnChart) is built through its
//! real `chart_data` factory entry point over genuine pinned-Python subjects
//! (Kerykeion 6.0.3 + libephemeris 3.2.1; see the `provenance.json` in each
//! referenced fixture directory), then rendered through `ChartDrawer` in
//! both styles and all three output variants (full, wheel-only, grid-only).
//!
//! These are structural wiring assertions, not byte-exact geometry: every
//! document must substitute all template keys (no `$key` residue), close
//! its root element, and carry its chart-type title. Sibling conformance
//! suites check individual fragments and geometry.

use std::path::PathBuf;

use kerykeion_core::foundation::models::Subject;
use kerykeion_core::rendering::charts::{ChartDrawer, ChartStyle, SvgRenderOptions};
use kerykeion_core::subjects::chart_data::{
    ChartData, ChartDataOptions, create_composite_chart_data, create_natal_chart_data,
    create_progression_chart_data, create_return_chart_data, create_single_wheel_return_chart_data,
    create_synastry_chart_data, create_transit_chart_data,
};
use kerykeion_core::subjects::composite::{CompositeHouseAnchor, CompositeSubjectFactory};
use kerykeion_core::techniques::returns::ReturnSubject;

fn workspace() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).to_owned()
}

fn load_subject(dir: &str, name: &str) -> Subject {
    let text = std::fs::read_to_string(workspace().join(dir).join(name)).unwrap();
    serde_json::from_str(&text).unwrap()
}

/// Load the canonical return model without deriving civil metadata.
fn load_return(name: &str) -> ReturnSubject {
    let text = std::fs::read_to_string(
        workspace()
            .join("validation/references/reference-return-chartdata")
            .join(name),
    )
    .unwrap();
    serde_json::from_str(&text).unwrap()
}

/// Structural checks shared by every rendered document.
fn check_document(svg: &str, context: &str) {
    assert!(
        !svg.contains('$'),
        "{context}: unsubstituted template key remains"
    );
    assert!(svg.contains("</svg>"), "{context}: root element closes");
}

/// Full chart in both styles plus both standalone variants.
fn check_all_variants(data: &ChartData, title_marker: &str, context: &str) {
    for style in [ChartStyle::Classic, ChartStyle::Modern] {
        let drawer = ChartDrawer::new(data).unwrap();
        let rendered = drawer
            .render_with_options(&SvgRenderOptions {
                style: Some(style),
                ..Default::default()
            })
            .unwrap();
        check_document(&rendered.svg, &format!("{context} {style:?} full"));
        assert!(
            rendered.svg.len() > 10_000,
            "{context} {style:?} full: document is a stub ({} bytes)",
            rendered.svg.len()
        );
        assert!(
            rendered.svg.contains(title_marker),
            "{context} {style:?} full: missing title marker {title_marker:?}"
        );
    }
    let drawer = ChartDrawer::new(data).unwrap();
    let wheel = drawer.render_wheel().unwrap();
    check_document(&wheel.svg, &format!("{context} wheel-only"));
    assert!(
        wheel.svg.len() > 2_000,
        "{context} wheel-only: document is a stub"
    );
    let drawer = ChartDrawer::new(data).unwrap();
    let grid = drawer.render_aspect_grid().unwrap();
    check_document(&grid.svg, &format!("{context} grid-only"));
    assert!(
        grid.svg.len() > 1_000,
        "{context} grid-only: document is a stub"
    );
}

#[test]
fn natal_full_output_wires_through_factory() {
    let subject = load_subject(
        "validation/references/reference-chartdata",
        "first_subject.json",
    );
    let name = subject.name.clone();
    let data = create_natal_chart_data(&subject, &ChartDataOptions::with_defaults()).unwrap();
    check_all_variants(&data, &name, "natal");
}

#[test]
fn synastry_full_output_wires_through_factory() {
    let first = load_subject(
        "validation/references/reference-chartdata",
        "first_subject.json",
    );
    let second = load_subject(
        "validation/references/reference-chartdata",
        "second_subject.json",
    );
    let data =
        create_synastry_chart_data(&first, &second, &ChartDataOptions::with_defaults()).unwrap();
    check_all_variants(&data, "Synastry", "synastry");
}

#[test]
fn transit_full_output_wires_through_factory() {
    let first = load_subject(
        "validation/references/reference-chartdata",
        "first_subject.json",
    );
    let second = load_subject(
        "validation/references/reference-chartdata",
        "second_subject.json",
    );
    let data =
        create_transit_chart_data(&first, &second, &ChartDataOptions::with_defaults()).unwrap();
    check_all_variants(&data, "Transits", "transit");
}

#[test]
fn progression_full_output_wires_through_factory() {
    let natal = load_subject(
        "validation/references/reference-progression-chartdata",
        "natal_subject.json",
    );
    let progressed = load_subject(
        "validation/references/reference-progression-chartdata",
        "progressed_subject.json",
    );
    let data =
        create_progression_chart_data(&natal, &progressed, &ChartDataOptions::with_defaults())
            .unwrap();
    check_all_variants(&data, "Progression", "progression");
}

#[test]
fn dual_return_full_output_wires_through_factory() {
    let natal = load_subject(
        "validation/references/reference-return-chartdata",
        "natal_subject.json",
    );
    let solar = load_return("solar_return_subject.json");
    let data =
        create_return_chart_data(&natal, &solar, &ChartDataOptions::with_defaults()).unwrap();
    check_all_variants(&data, "Return", "dual return");
}

#[test]
fn single_return_full_output_wires_through_factory() {
    let solar = load_return("solar_return_subject.json");
    let data =
        create_single_wheel_return_chart_data(&solar, &ChartDataOptions::with_defaults()).unwrap();
    check_all_variants(&data, "Return", "single return");
}

#[test]
fn composite_full_output_wires_through_factory() {
    let first = load_subject(
        "validation/references/reference-composite-chartdata",
        "parent_a.json",
    );
    let second = load_subject(
        "validation/references/reference-composite-chartdata",
        "parent_b.json",
    );
    let factory =
        CompositeSubjectFactory::new(&first, &second, None, CompositeHouseAnchor::Auto).unwrap();
    let composite = factory.midpoint().unwrap();
    let data = create_composite_chart_data(&composite, &ChartDataOptions::with_defaults()).unwrap();
    check_all_variants(&data, "Composite Chart", "composite");
}
