//! Typed report presentation over the existing exact stored fixtures.

use kerykeion_core::reports::report::{
    self, ReportGenerator, ReportModel, ReportSettings, data, presentation::PresentationLimit,
    subject_sections::SubjectSection, table::TableError,
};
use kerykeion_core::subjects::chart_data::{ChartType, SingleChartData, StoredChartDocument};
use kerykeion_core::subjects::composite::CompositeSubject;
use std::cell::Cell;
use std::collections::HashMap;

const NATAL: &str =
    include_str!("../../validation/references/reference-report/single_natal.input.json");
const COMPOSITE: &str =
    include_str!("../../validation/references/reference-report/composite_subject.input.json");

#[test]
fn report_chart_options_retain_original_models_settings_and_row_limits() {
    let chart: Box<SingleChartData> = serde_json::from_str(NATAL).unwrap();
    assert!(chart.aspects.len() > 1);
    let first = &chart.aspects[0];
    let aspects = HashMap::from([(first.aspect.to_lowercase(), "fixture aspect".into())]);
    let movements = HashMap::from([(
        first.aspect_movement.as_str().into(),
        "fixture movement".into(),
    )]);
    let generator = ReportGenerator::with_presentation_limit(
        ReportModel::SingleChart(&chart),
        true,
        PresentationLimit::DropLast(1),
    )
    .with_chart_type("Progression")
    .with_settings(ReportSettings {
        aspect_symbols: Some(&aspects),
        movement_symbols: Some(&movements),
        horary_labels: None,
    });
    assert!(generator.title_banner().contains("Secondary Progression"));
    let text = generator.generate_report(None, None).unwrap();
    assert!(text.contains(&format!(
        "Aspects (showing {} of {})",
        chart.aspects.len() - 1,
        chart.aspects.len()
    )));
    assert!(text.contains("fixture aspect"));
    assert!(text.contains("fixture movement"));
    assert!(
        !generator
            .generate_report(None, Some(None))
            .unwrap()
            .contains("Aspects (showing")
    );

    let raw =
        kerykeion_core::foundation::json::Value::from_value(serde_json::from_str(NATAL).unwrap());
    let stored = StoredChartDocument::from_model_document("SingleChartDataModel", &raw).unwrap();
    let model = ReportModel::StoredChart(&stored);
    let ReportModel::StoredChart(borrowed) = model else {
        unreachable!()
    };
    assert!(std::ptr::eq(borrowed, &stored));
    assert_eq!(
        ReportGenerator::with_defaults(model).title_banner(),
        ReportGenerator::with_defaults(ReportModel::SingleChart(&chart)).title_banner()
    );

    // A decoded composite owns two full subjects and needs the same
    // enlarged debug test stack as the pinned reference comparison.
    std::thread::Builder::new()
        .stack_size(256 * 1024 * 1024)
        .spawn(verify_borrowed_composite_report)
        .unwrap()
        .join()
        .unwrap();
}

fn verify_borrowed_composite_report() {
    let mut chart: Box<SingleChartData> = serde_json::from_str(NATAL).unwrap();
    chart.chart_type = ChartType::Composite;
    let generator = ReportGenerator::with_defaults(ReportModel::SingleChart(&chart));
    assert_eq!(
        generator.print_report(None, None),
        Err(TableError::MissingCompositeSubject)
    );
    let composite: Box<CompositeSubject> = serde_json::from_str(COMPOSITE).unwrap();
    let generator = generator.with_composite_subject(&composite);
    let text = generator.generate_report(None, None).unwrap();
    assert!(text.contains("Composite Report"));
    assert!(text.contains(&composite.first_subject.name));
    assert!(text.contains(&composite.second_subject.name));
}

#[test]
fn report_catalog_decision_uses_existing_star_fields_only() {
    let mut chart: Box<SingleChartData> = serde_json::from_str(NATAL).unwrap();
    chart.subject.fixed_stars.clear();
    assert!(
        !ReportGenerator::with_defaults(ReportModel::Subject(&chart.subject))
            .needs_catalog_metadata()
    );
    chart
        .subject
        .fixed_stars
        .push(chart.subject.sun.as_ref().unwrap().clone());
    assert!(
        ReportGenerator::with_defaults(ReportModel::Subject(&chart.subject))
            .needs_catalog_metadata()
    );
}

#[test]
fn report_text_and_section_helpers_preserve_control_and_callback_semantics() {
    assert_eq!(report::sanitize("A\u{001b}B\u{007f}\n\r\tC"), "AB\n\r\tC");
    for (category, width) in [("W", 2), ("F", 2), ("A", 1), ("N", 1), ("", 1)] {
        assert_eq!(report::unicode_column_width(category), width);
    }
    let points = [
        65, 27, 91, 51, 49, 109, 0xd800, 27, 91, 0x661, 109, 90, 27, 91,
    ];
    assert_eq!(
        report::without_color_points(&points),
        [65, 0xd800, 27, 91, 0x661, 109, 90, 27, 91]
    );
    assert_eq!(
        report::without_color_points_by(&points, |v| (48..=57).contains(&v) || v == 0x661),
        [65, 0xd800, 90, 27, 91]
    );
    let rows = [vec!["H".into()], vec!["A".into()]];
    let calls = Cell::new(0);
    let table = report::ascii_table_by(&rows, Some("T"), |text| {
        calls.set(calls.get() + 1);
        text.len()
    })
    .unwrap();
    assert_eq!(table, "+T--+\n| H |\n+---+\n| A |\n+---+");
    assert!(calls.get() > 0);
    assert_eq!(
        report::ascii_table_by(&[vec!["a\rb".into(), "c".into()]], None, str::len),
        Err(TableError::InconsistentLines)
    );
    assert_eq!(
        TableError::InvalidModel.to_string(),
        "report model fields could not be converted"
    );
    assert_eq!(TableError::InvalidModel.context_message(), "");

    let mut observed = Vec::new();
    let sections: Result<Vec<_>, &str> = report::subject_sections::compose(|section| {
        observed.push(section);
        if section == SubjectSection::Stars {
            return Err("render failed");
        }
        Ok(section.helper())
    });
    assert_eq!(sections, Err("render failed"));
    assert_eq!(
        observed,
        [
            SubjectSection::Data,
            SubjectSection::Points,
            SubjectSection::Lots,
            SubjectSection::Stars
        ]
    );
    assert_eq!(SubjectSection::Lots.helper(), "_lots_report");
    assert_eq!(SubjectSection::Lots.title(), Some("Arabic Parts"));
    assert_eq!(SubjectSection::LunarPhase.title(), None);
}

#[test]
fn report_technique_data_retains_exact_integer_dignity_and_bond_values() {
    use serde_json::json;
    let integer: data::Integer = serde_json::from_value(json!("92233720368547758080")).unwrap();
    assert_eq!(integer.to_string(), "92233720368547758080");
    assert!(serde_json::from_value::<data::Integer>(json!(3.5)).is_err());
    let horary: data::Horary = serde_json::from_value(json!({
        "querent": {"house": 1, "essential_dignity": "fixture dignity"},
        "quesited": {"house": 7},
        "considerations": [{"key": "fixture", "status": "present"}]
    }))
    .unwrap();
    assert_eq!(
        horary.querent.essential_dignity.as_deref(),
        Some("fixture dignity")
    );
    let labels = HashMap::from([("fixture".into(), "fixture consideration".into())]);
    let model = data::Technique::Horary(horary);
    let text = ReportGenerator::with_defaults(ReportModel::Technique(&model))
        .with_settings(ReportSettings {
            horary_labels: Some(&labels),
            ..ReportSettings::default()
        })
        .generate_report(None, None)
        .unwrap();
    assert!(text.contains("fixture dignity"));
    assert!(text.contains("fixture consideration"));
    for loosed in [false, true] {
        let releasing: data::Releasing = serde_json::from_value(json!({
            "lot": "fortune", "lot_sign": "Ari", "lot_degree": 12.5,
            "periods": [{
                "level": 1, "sign": "Ari", "years": 1.0, "start": "fixture start",
                "end": "fixture end", "is_angular": false, "is_loosing_the_bond": loosed
            }]
        }))
        .unwrap();
        assert_eq!(releasing.periods[0].is_loosing_the_bond, loosed);
        let model = data::Technique::Releasing(releasing);
        let text = ReportGenerator::with_defaults(ReportModel::Technique(&model))
            .generate_report(None, None)
            .unwrap();
        let row = text
            .lines()
            .find(|line| line.contains("fixture start"))
            .unwrap();
        assert_eq!(row.contains('*'), loosed);
    }
}

#[test]
fn report_print_emits_one_report_and_trailing_newline() {
    use kerykeion_core::analysis::receptions::MutualReceptions;
    use std::process::Command;

    const CHILD: &str = "KERYKEION_PRINT_REPORT_CONTRACT_CHILD";
    const METHOD: &str = "report_contracts::report_print_emits_one_report_and_trailing_newline";
    let model = MutualReceptions {
        receptions: Vec::new(),
    };
    let generator = ReportGenerator::with_defaults(ReportModel::Receptions(&model));
    if std::env::var_os(CHILD).is_some() {
        generator.print_report(None, None).unwrap();
        return;
    }
    let child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", METHOD, "--nocapture"])
        .env(CHILD, "1")
        .output()
        .unwrap();
    assert!(child.status.success(), "{child:?}");
    let expected = generator.generate_report(None, None).unwrap() + "\n";
    let output = String::from_utf8(child.stdout).unwrap();
    assert_eq!(output.matches(&expected).count(), 1);
}
