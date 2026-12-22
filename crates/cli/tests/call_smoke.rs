//! End-to-end smoke for the guarded `call` dispatcher
//! over the public API through the real binary.
//!
//! `call --list` emits the registry targets, `call TARGET --explain` the
//! parameter rows (both need no profile); all ninety-four registered
//! member targets (the drawer septet, the report pair, the strategy pair,
//! the composite/return chart-data trio plus every previously wired
//! static/classmethod, dual-subject instance and event-search target)
//! invoke real factories over read-only stored profiles with
//! text/json/xml/svg and envelope roles; unknown targets,
//! params, slots and coercions refuse as invalid input (exit 4), unknown
//! options as usage (exit 2). The store is a temporary directory wired via
//! `XDG_CONFIG_HOME`, so user profiles are never touched.

mod common;

use std::process::Command;

/// Run the built binary with `args` and `store` as the profile home.
fn run(args: &[&str], store: &std::path::Path) -> (String, String, i32) {
    let binary = common::binary();
    let output = Command::new(binary)
        .args(args)
        .env("XDG_CONFIG_HOME", store)
        .env("KERYKEION_CLI_FORMAT", "json")
        .output()
        .expect("the kerykeion binary runs");
    (
        String::from_utf8(output.stdout).expect("stdout is UTF-8"),
        String::from_utf8(output.stderr).expect("stderr is UTF-8"),
        output.status.code().unwrap_or(-1),
    )
}

/// A fresh profile home seeded with the Rome birth recipe.
fn seeded_store(tag: &str) -> std::path::PathBuf {
    let home = std::env::temp_dir().join(format!(
        "kerykeion-call-smoke-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock runs")
            .as_nanos()
    ));
    std::fs::create_dir_all(&home).expect("home is creatable");
    let (out, err, code) = run(
        &[
            "subject",
            "save",
            "ada",
            "--date",
            "1990-07-15",
            "--time",
            "10:30",
            "--lat",
            "41.9",
            "--lng",
            "12.5",
            "--tz",
            "Europe/Rome",
        ],
        &home,
    );
    assert_eq!(code, 0, "seed save: {err} {out}");
    home
}

#[test]
fn call_zodiacal_releasing_reuses_shared_stage_owner() {
    let store = seeded_store("zodiacal-stages");
    let (called, err, code) = run(
        &[
            "call",
            "ZodiacalReleasingFactory.from_subject",
            "-s",
            "ada",
            "--param",
            "levels=1",
            "--param",
            "life_cap_years=1",
        ],
        &store,
    );
    assert_eq!(code, 0, "call zodiacal releasing: {err}");
    let (direct, err, code) = run(
        &[
            "technique",
            "zr",
            "-s",
            "ada",
            "--levels",
            "1",
            "--life-cap-years",
            "1",
        ],
        &store,
    );
    assert_eq!(code, 0, "technique zodiacal releasing: {err}");
    assert_eq!(called, direct);
    let payload: serde_json::Value = serde_json::from_str(&called).unwrap();
    assert_eq!(payload["periods"].as_array().unwrap().len(), 1);
    assert_eq!(payload["current_path"], serde_json::json!([]));
    std::fs::remove_dir_all(store).unwrap();
}

#[test]
fn call_zodiacal_releasing_default_cap_is_source_one_hundred() {
    let store = seeded_store("zodiacal-default");
    let (default, err, code) = run(
        &[
            "call",
            "ZodiacalReleasingFactory.from_subject",
            "-s",
            "ada",
            "--param",
            "levels=1",
        ],
        &store,
    );
    assert_eq!(code, 0, "default zodiacal releasing: {err}");
    let (explicit, err, code) = run(
        &[
            "call",
            "ZodiacalReleasingFactory.from_subject",
            "-s",
            "ada",
            "--param",
            "levels=1",
            "--param",
            "life_cap_years=100",
        ],
        &store,
    );
    assert_eq!(code, 0, "explicit zodiacal releasing: {err}");
    assert!(
        default == explicit,
        "default release must use the explicit 100-year cap"
    );
    std::fs::remove_dir_all(store).unwrap();
}

#[test]
fn call_profections_reuses_technique_stage_owner() {
    let store = seeded_store("profection-stages");
    let (called, err, code) = run(
        &[
            "call",
            "ProfectionsFactory.from_subject",
            "-s",
            "ada",
            "--param",
            "target_date=2025-06-01",
            "--param",
            "years_before=0",
            "--param",
            "years_after=0",
        ],
        &store,
    );
    assert_eq!(code, 0, "call profections: {err}");
    let (direct, err, code) = run(
        &[
            "technique",
            "profections",
            "-s",
            "ada",
            "--target-date",
            "2025-06-01",
            "--years-before",
            "0",
            "--years-after",
            "0",
        ],
        &store,
    );
    assert_eq!(code, 0, "technique profections: {err}");
    assert_eq!(called, direct);
    let payload: serde_json::Value = serde_json::from_str(&called).unwrap();
    assert_eq!(payload["years"].as_array().unwrap().len(), 1);
    assert_eq!(payload["current"], payload["years"][0]);
    std::fs::remove_dir_all(store).unwrap();
}

#[test]
fn call_list_and_explain_run_without_a_profile() {
    let store = seeded_store("list");
    let (out, err, code) = run(&["call", "--list"], &store);
    assert_eq!(code, 0, "list: {err}");
    assert!(out.contains("\"ProfectionsFactory\""), "targets: {out}");
    assert!(out.contains("\"available_methods\""), "members: {out}");
    assert!(err.is_empty(), "list is quiet: {err}");

    let (out, err, code) = run(
        &["call", "ProfectionsFactory.from_subject", "--explain"],
        &store,
    );
    assert_eq!(code, 0, "explain: {err}");
    assert!(out.contains("\"target_date\""), "rows: {out}");
    assert!(out.contains("\"subject\""), "slot row: {out}");
}

#[test]
fn call_invokes_wired_targets_with_format_roles() {
    let store = seeded_store("invoke");
    let (out, err, code) = run(
        &[
            "call",
            "ProfectionsFactory.from_subject",
            "-s",
            "ada",
            "--param",
            "target_date=2025-06-01",
        ],
        &store,
    );
    assert_eq!(code, 0, "invoke: {err}");
    assert!(out.contains("\"lord\": \"Moon\""), "payload: {out}");

    // Same factory, same library defaults: `call` matches `technique`.
    let (called, _, code) = run(
        &[
            "call",
            "ProfectionsFactory.from_subject",
            "-s",
            "ada",
            "--param",
            "target_date=2025-06-01",
        ],
        &store,
    );
    assert_eq!(code, 0);
    let (direct, _, code) = run(
        &[
            "technique",
            "profections",
            "-s",
            "ada",
            "--target-date",
            "2025-06-01",
        ],
        &store,
    );
    assert_eq!(code, 0);
    assert_eq!(called, direct, "call matches technique");

    // Explicit params travel: zr with the technique life-cap matches too.
    let (called, _, code) = run(
        &[
            "call",
            "ZodiacalReleasingFactory.from_subject",
            "-s",
            "ada",
            "--param",
            "life_cap_years=100",
        ],
        &store,
    );
    assert_eq!(code, 0);
    let (direct, _, code) = run(&["technique", "zr", "-s", "ada"], &store);
    assert_eq!(code, 0);
    assert_eq!(called, direct, "call zr matches technique zr");

    for (target, extra, marker) in [
        (
            "FirdariaFactory.from_subject",
            "target_date=2025-06-01",
            "\"periods\"",
        ),
        (
            "DominantsFactory.from_subject",
            "strategy=elemental",
            "\"elemental\"",
        ),
        ("MutualReceptionsFactory.from_subject", "", "\"receptions\""),
        ("HoraryIndicatorsFactory.from_subject", "", "\"querent\""),
    ] {
        let mut args = vec!["call", target, "-s", "ada"];
        let param;
        if !extra.is_empty() {
            param = format!("--param={extra}");
            args.push(&param);
        }
        let (out, err, code) = run(&args, &store);
        assert_eq!(code, 0, "{target}: {err}");
        assert!(out.contains(marker), "{target}: {out}");
    }

    let (out, _, code) = run(&["call", "DominantsFactory.available_methods"], &store);
    assert_eq!(code, 0);
    assert!(out.contains("\"modern\""), "methods: {out}");

    // Text is the library report; xml/svg name their pinned refusals.
    let (out, _, code) = run(
        &[
            "call",
            "ProfectionsFactory.from_subject",
            "-s",
            "ada",
            "--param",
            "target_date=2025-06-01",
            "-f",
            "text",
        ],
        &store,
    );
    assert_eq!(code, 0);
    assert!(out.contains("Annual Profections"), "report: {out}");
    let (_, err, code) = run(
        &[
            "call",
            "ProfectionsFactory.from_subject",
            "-s",
            "ada",
            "-f",
            "xml",
        ],
        &store,
    );
    assert_eq!(code, 4, "xml refusal");
    assert!(err.contains("ProfectionsModel"), "xml: {err}");
    let (_, err, code) = run(
        &[
            "call",
            "ProfectionsFactory.from_subject",
            "-s",
            "ada",
            "-f",
            "svg",
        ],
        &store,
    );
    assert_eq!(code, 5, "svg refusal");
    assert!(err.contains("chart-data model"), "svg: {err}");

    let (out, _, code) = run(
        &[
            "call",
            "ProfectionsFactory.from_subject",
            "-s",
            "ada",
            "--envelope",
        ],
        &store,
    );
    assert_eq!(code, 0);
    assert!(out.contains("\"data\""), "envelope: {out}");
}

#[test]
fn call_refusals_keep_exit_roles() {
    let store = seeded_store("refusals");
    let (_, err, code) = run(&["call"], &store);
    assert_eq!(code, 4, "missing target");
    assert!(err.contains("call needs a target"), "stderr: {err}");

    let (_, err, code) = run(&["call", "Nope.from_subject", "-s", "ada"], &store);
    assert_eq!(code, 4, "off-list owner");
    assert!(err.contains("'Nope'"), "stderr: {err}");

    let (_, err, code) = run(&["call", "ProfectionsFactory.bogus", "-s", "ada"], &store);
    assert_eq!(code, 4, "unknown member");
    assert!(err.contains("has no public member"), "stderr: {err}");

    let (_, err, code) = run(
        &[
            "call",
            "ProfectionsFactory.from_subject",
            "-s",
            "ada",
            "--param",
            "dat=2025",
        ],
        &store,
    );
    assert_eq!(code, 4, "unknown param");
    assert!(err.contains("known:"), "stderr: {err}");

    let (_, err, code) = run(
        &[
            "call",
            "ProfectionsFactory.from_subject",
            "-s",
            "ada",
            "--param",
            "years_before=many",
        ],
        &store,
    );
    assert_eq!(code, 4, "coercion");
    assert!(err.contains("invalid literal for int()"), "stderr: {err}");

    let (_, err, code) = run(&["call", "ProfectionsFactory.from_subject"], &store);
    assert_eq!(code, 4, "missing subject");
    assert!(
        err.contains(
            "ProfectionsFactory.from_subject() missing 1 required positional argument: 'subject'"
        ),
        "stderr: {err}"
    );

    let (_, err, code) = run(
        &["call", "ChartDataFactory.create_composite_chart_data"],
        &store,
    );
    assert_eq!(code, 4, "missing composite document");
    assert!(
        err.contains("ChartDataFactory.create_composite_chart_data() missing 1 required positional argument: 'composite_subject'"),
        "stderr: {err}"
    );

    let (_, _, code) = run(&["call", "--bogus"], &store);
    assert_eq!(code, 2, "unknown option is usage");
}

#[test]
fn call_composite_pair_runs_over_the_binary() {
    let store = seeded_store("composite");
    let (out, err, code) = run(
        &[
            "subject",
            "save",
            "bob",
            "--date",
            "1985-03-22",
            "--time",
            "08:15",
            "--lat",
            "41.9",
            "--lng",
            "12.5",
            "--tz",
            "Europe/Rome",
        ],
        &store,
    );
    assert_eq!(code, 0, "seed bob: {err} {out}");

    let (out, err, code) = run(
        &[
            "call",
            "CompositeSubjectFactory.get_midpoint_composite_subject_model",
            "-s",
            "ada",
            "-S",
            "bob",
        ],
        &store,
    );
    assert_eq!(code, 0, "midpoint: {err}");
    assert!(
        out.contains("\"composite_chart_type\": \"Midpoint\""),
        "payload: {out}"
    );
    assert!(out.contains("ada and bob Composite Chart"), "name: {out}");

    let (out, err, code) = run(
        &[
            "call",
            "CompositeSubjectFactory.get_davison_composite_subject_model",
            "-s",
            "ada",
            "-S",
            "bob",
        ],
        &store,
    );
    assert_eq!(code, 0, "davison: {err}");
    assert!(
        out.contains("\"composite_chart_type\": \"Davison\""),
        "payload: {out}"
    );

    let (out, err, code) = run(
        &[
            "call",
            "CompositeSubjectFactory.get_midpoint_composite_subject_model",
            "-s",
            "ada",
            "-S",
            "bob",
            "-f",
            "xml",
        ],
        &store,
    );
    assert_eq!(code, 0, "xml: {err}");
    assert!(out.contains("<composite_info"), "xml: {out}");

    let (_, err, code) = run(
        &[
            "call",
            "CompositeSubjectFactory.get_midpoint_composite_subject_model",
            "-s",
            "ada",
            "-f",
            "json",
        ],
        &store,
    );
    assert_eq!(code, 4, "missing second subject");
    assert!(
        err.contains("CompositeSubjectFactory.__init__() missing 1 required positional argument: 'second_subject'"),
        "stderr: {err}"
    );
}

#[test]
fn call_transits_pair_runs_over_the_binary() {
    // The transits-range instance pair runs over the `-s` natal chart plus
    // the `--param ephemeris_data_points` inline subject-document array
    // (the pin's `TypeAdapter` list shape): moments
    // carry the transit snapshots, events the per-pass timeline.
    let store = seeded_store("transits");
    let (out, err, code) = run(
        &[
            "call",
            "EphemerisDataFactory.get_ephemeris_data_as_astrological_subjects",
            "--param",
            "start_datetime=2024-01-01",
            "--param",
            "end_datetime=2024-01-03",
        ],
        &store,
    );
    assert_eq!(code, 0, "series: {err}");
    let subjects: serde_json::Value = serde_json::from_str(&out).expect("subjects JSON");
    let items = subjects.as_array().expect("subject list");
    assert_eq!(items.len(), 3, "samples: {out}");
    let mut paths = Vec::with_capacity(items.len());
    for (index, subject) in items.iter().enumerate() {
        let path = store.join(format!("transit-point-{index}.json"));
        std::fs::write(
            &path,
            serde_json::to_string(subject).expect("subject serializes"),
        )
        .expect("point is writable");
        paths.push(path.to_string_lossy().into_owned());
    }
    // Preserve the old path-array case as a refusal: a JSON model sequence
    // accepts inline objects, without loading a file for an element string.
    let path_series = serde_json::to_string(&paths).expect("paths serialize");
    let path_param = format!("--param=ephemeris_data_points={path_series}");
    let (out, err, code) = run(
        &[
            "call",
            "TransitsTimeRangeFactory.get_transit_moments",
            "-s",
            "ada",
            path_param.as_str(),
        ],
        &store,
    );
    assert_eq!(code, 4);
    assert!(out.is_empty());
    assert!(err.starts_with("kerykeion: error:"));
    assert!(err.contains("object"));
    let series = serde_json::to_string(items).expect("subjects serialize");
    let param = format!("--param=ephemeris_data_points={series}");

    let (out, err, code) = run(
        &[
            "call",
            "TransitsTimeRangeFactory.get_transit_moments",
            "-s",
            "ada",
            param.as_str(),
        ],
        &store,
    );
    assert_eq!(code, 0, "moments: {err}");
    assert!(out.contains("\"transits\""), "payload: {out}");

    let (out, err, code) = run(
        &[
            "call",
            "TransitsTimeRangeFactory.get_transit_events",
            "-s",
            "ada",
            param.as_str(),
        ],
        &store,
    );
    assert_eq!(code, 0, "events: {err}");
    assert!(out.contains("\"events\""), "payload: {out}");

    let (out, err, code) = run(
        &[
            "call",
            "TransitsTimeRangeFactory.get_transit_moments",
            "-s",
            "ada",
            param.as_str(),
            "-f",
            "xml",
        ],
        &store,
    );
    assert_eq!(code, 0, "xml: {err}");
    assert!(out.contains("transit_analysis"), "xml: {out}");

    let (_, err, code) = run(
        &[
            "call",
            "TransitsTimeRangeFactory.get_transit_moments",
            "-s",
            "ada",
            "-f",
            "json",
        ],
        &store,
    );
    assert_eq!(code, 4, "missing series");
    assert!(
        err.contains("TransitsTimeRangeFactory.__init__() missing 1 required positional argument: 'ephemeris_data_points'"),
        "stderr: {err}"
    );
}

#[test]
fn call_drawer_report_strategy_run_over_the_binary() {
    // The drawer septet, the report pair and the strategy pair invoke over
    // `--param` model-document JSON files produced by the binary itself
    // (the pin's file-backed model coercion); `compute` keeps the pin's
    // `NotImplementedError` refusal (exit 1), `print_report` prints the
    // report and then emits the pin's `None` payload.
    let store = seeded_store("drawer-report");
    let docs = store.join("docs");
    std::fs::create_dir_all(&docs).expect("docs dir is creatable");
    let subject_doc = docs.join("subject.json");
    let (out, err, code) = run(
        &[
            "call",
            "AstrologicalSubjectFactory.from_birth_data",
            "--param",
            "name=Ada",
            "--param",
            "year=1990",
            "--param",
            "month=7",
            "--param",
            "day=15",
            "--param",
            "hour=10",
            "--param",
            "minute=30",
            "--param",
            "lat=41.9",
            "--param",
            "lng=12.5",
            "--param",
            "tz_str=Europe/Rome",
            "--param",
            "online=false",
            "-f",
            "json",
            "-o",
            subject_doc.to_str().expect("doc path is UTF-8"),
        ],
        &store,
    );
    assert_eq!(code, 0, "subject doc: {err} {out}");
    let natal_doc = docs.join("natal.json");
    let chart_param = format!("--param=chart_data={}", natal_doc.display());
    let (out, err, code) = run(
        &[
            "call",
            "ChartDataFactory.create_natal_chart_data",
            "-s",
            "ada",
            "-f",
            "json",
            "-o",
            natal_doc.to_str().expect("doc path is UTF-8"),
        ],
        &store,
    );
    assert_eq!(code, 0, "natal doc: {err} {out}");

    let (out, err, code) = run(
        &[
            "call",
            "ChartDrawer.generate_svg_string",
            chart_param.as_str(),
            "-f",
            "text",
        ],
        &store,
    );
    assert_eq!(code, 0, "drawer svg: {err}");
    assert!(out.contains("<svg"), "document: {out}");

    let model_param = format!("--param=model={}", natal_doc.display());
    let (out, err, code) = run(
        &[
            "call",
            "ReportGenerator.generate_report",
            model_param.as_str(),
            "-f",
            "text",
        ],
        &store,
    );
    assert_eq!(code, 0, "report text: {err}");
    assert!(out.contains("Natal Chart Report"), "report: {out}");

    let subject_param = format!("--param=model={}", subject_doc.display());
    let (out, err, code) = run(
        &[
            "call",
            "ReportGenerator.print_report",
            subject_param.as_str(),
            "-f",
            "text",
        ],
        &store,
    );
    assert_eq!(code, 0, "print_report: {err}");
    assert!(out.contains("Astrological Subject"), "report: {out}");
    assert!(out.ends_with("\nnull\n"), "None payload: {out}");

    let (_, err, code) = run(
        &[
            "call",
            "BaseDominantStrategy.compute",
            "-s",
            "ada",
            "--param",
            "config={}",
        ],
        &store,
    );
    assert_eq!(code, 1, "base compute refuses");
    assert!(
        err.contains("must implement compute(subject, config)"),
        "stderr: {err}"
    );

    let (out, err, code) = run(
        &[
            "call",
            "BaseDominantStrategy.build_model",
            "--param",
            "categories={\"planets\": {\"scores\": {\"Sun\": 12.5}}}",
            "-f",
            "json",
        ],
        &store,
    );
    assert_eq!(code, 1, "raw category keeps Source refusal: {err}");
    assert!(out.is_empty());
    assert!(err.contains("'dict' object has no attribute 'scores'"));
    let (out, err, code) = run(
        &[
            "call",
            "BaseDominantStrategy.build_model",
            "--param",
            "categories={}",
            "-f",
            "json",
        ],
        &store,
    );
    assert_eq!(code, 0, "default empty model: {err}");
    assert!(out.contains("\"strategy_name\": \"base\""), "model: {out}");
}

#[test]
fn call_chart_data_trio_runs_over_the_binary() {
    // The composite/return chart-data trio builds from `--param`
    // model-document JSON files produced by the binary itself: the
    // composite entry from the midpoint composite document, the return
    // entry from `-s` plus the solar-return document, the single-wheel
    // entry from the return document alone (incl. the real wheel svg).
    let store = seeded_store("chart-trio");
    let (out, err, code) = run(
        &[
            "subject",
            "save",
            "bob",
            "--date",
            "1988-08-22",
            "--time",
            "14:30",
            "--lat",
            "45.5",
            "--lng",
            "9.2",
            "--tz",
            "Europe/Rome",
        ],
        &store,
    );
    assert_eq!(code, 0, "seed bob: {err} {out}");
    let docs = store.join("docs");
    std::fs::create_dir_all(&docs).expect("docs dir is creatable");
    let composite_doc = docs.join("composite.json");
    let (out, err, code) = run(
        &[
            "call",
            "CompositeSubjectFactory.get_midpoint_composite_subject_model",
            "-s",
            "ada",
            "-S",
            "bob",
            "-f",
            "json",
            "-o",
            composite_doc.to_str().expect("doc path is UTF-8"),
        ],
        &store,
    );
    assert_eq!(code, 0, "composite doc: {err} {out}");
    let composite_param = format!("--param=composite_subject={}", composite_doc.display());
    let (out, err, code) = run(
        &[
            "call",
            "ChartDataFactory.create_composite_chart_data",
            composite_param.as_str(),
            "-f",
            "json",
        ],
        &store,
    );
    assert_eq!(code, 0, "composite chart data: {err}");
    assert!(
        out.contains("\"chart_type\": \"Composite\""),
        "payload: {out}"
    );
    let payload: serde_json::Value = serde_json::from_str(&out).expect("composite JSON");
    // This midpoint and both existing tropical parents have no USER epoch;
    // the ordinary Sun is not a catalog star. Public nulls survive nesting.
    for (subject, label) in [
        (&payload["subject"], "composite"),
        (&payload["subject"]["first_subject"], "first parent"),
        (&payload["subject"]["second_subject"], "second parent"),
    ] {
        for field in ["custom_ayanamsa_t0", "custom_ayanamsa_ayan_t0"] {
            assert_eq!(
                subject.get(field),
                Some(&serde_json::Value::Null),
                "{label}: public field {field}"
            );
        }
        assert_eq!(
            subject["sun"].get("magnitude"),
            Some(&serde_json::Value::Null),
            "{label}: point public magnitude"
        );
    }
    for sidecar in ["single_return_type", "composite_info"] {
        assert!(
            payload.get(sidecar).is_none(),
            "private root sidecar {sidecar}"
        );
    }
    let (out, err, code) = run(
        &[
            "call",
            "ChartDataFactory.create_composite_chart_data",
            composite_param.as_str(),
            "-f",
            "svg",
        ],
        &store,
    );
    assert_eq!(code, 0, "composite svg: {err}");
    assert!(out.contains("<svg"), "document: {out}");

    let return_doc = docs.join("return.json");
    let (out, err, code) = run(
        &[
            "call",
            "PlanetaryReturnFactory.next_return_from_year",
            "-s",
            "ada",
            "--param",
            "online=false",
            "--param",
            "lng=12.5",
            "--param",
            "lat=41.9",
            "--param",
            "tz_str=Europe/Rome",
            "--param",
            "year=2025",
            "--param",
            "return_type=Solar",
            "-f",
            "json",
            "-o",
            return_doc.to_str().expect("doc path is UTF-8"),
        ],
        &store,
    );
    assert_eq!(code, 0, "return doc: {err} {out}");
    let return_param = format!("--param=return_subject={}", return_doc.display());
    let (out, err, code) = run(
        &[
            "call",
            "ChartDataFactory.create_return_chart_data",
            "-s",
            "ada",
            return_param.as_str(),
            "-f",
            "json",
        ],
        &store,
    );
    assert_eq!(code, 0, "return chart data: {err}");
    assert!(
        out.contains("\"chart_type\": \"DualReturnChart\""),
        "payload: {out}"
    );
    let (out, err, code) = run(
        &[
            "call",
            "ChartDataFactory.create_single_wheel_return_chart_data",
            return_param.as_str(),
            "-f",
            "json",
        ],
        &store,
    );
    assert_eq!(code, 0, "single-wheel chart data: {err}");
    assert!(
        out.contains("\"chart_type\": \"SingleReturnChart\""),
        "payload: {out}"
    );
    let (out, err, code) = run(
        &[
            "call",
            "ChartDataFactory.create_single_wheel_return_chart_data",
            return_param.as_str(),
            "-f",
            "svg",
        ],
        &store,
    );
    assert_eq!(code, 0, "single-wheel svg: {err}");
    assert!(out.contains("<svg"), "document: {out}");
}
/// A raw bool admitted by the constructor union must not change the selected
/// report model when its file is read again during actual acquisition.
#[test]
fn call_report_model_preserves_admitted_subject_boolean_scalars() {
    let store = std::env::temp_dir().join(format!(
        "kerykeion-report-model-bool-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&store).unwrap();
    let path = store.join("model.json");
    let mut subject: serde_json::Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../validation/references/reference-aspects/first_subject.json"
    )))
    .unwrap();
    subject["name"] = serde_json::json!("Owned report subject");
    let invoke = |document: &serde_json::Value| {
        std::fs::write(&path, serde_json::to_vec(document).unwrap()).unwrap();
        let parameter = format!("model={}", path.display());
        run(
            &[
                "call",
                "ReportGenerator.generate_report",
                "--param",
                &parameter,
                "--format",
                "json",
            ],
            &store,
        )
    };
    let (out, err, code) = invoke(&subject);
    assert_eq!(code, 0, "baseline subject report: {err}");
    assert!(err.is_empty(), "{err}");
    let expected: String = serde_json::from_str(&out).unwrap();
    assert!(expected.contains("Astrological Subject"));
    assert!(expected.contains("Owned report subject"));

    // The later default-list arm remains available. Its success must not hide
    // a failure to re-read an earlier, already admitted dated-subject arm.
    let (out, err, code) = invoke(&serde_json::json!({}));
    assert_eq!(code, 0, "default receptions report: {err}");
    assert!(err.is_empty(), "{err}");
    let fallback: String = serde_json::from_str(&out).unwrap();
    assert!(fallback.contains("Mutual Receptions"));
    assert!(!fallback.contains("Astrological Subject"));

    for raw in [serde_json::json!("TrUe"), serde_json::json!(1)] {
        let mut supplied = subject.clone();
        supplied["is_diurnal"] = raw.clone();
        let (out, err, code) = invoke(&supplied);
        assert_eq!(code, 0, "admitted bool {raw}: {err}");
        assert!(err.is_empty(), "{err}");
        let actual: String = serde_json::from_str(&out).unwrap();
        assert!(
            actual.contains("Astrological Subject"),
            "wrong model for {raw}"
        );
        assert!(
            actual == expected,
            "subject report changed for admitted bool {raw}"
        );
    }
    std::fs::remove_dir_all(store).unwrap();
}

/// File-backed technique reports re-read the original admitted JSON document.
/// Exercise each affected arm through the binary; no factory/backend computes
/// or normalizes this input between coercion and the actual report consumer.
mod report_technique_numeric_admission {
    use serde_json::{Value, json};
    use std::path::{Path, PathBuf};

    /// Create one owned profile/file root without accessing a user recipe.
    fn store(tag: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "kerykeion-report-technique-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    /// Write owned JSON and invoke the real report command at its normal stack.
    /// The CLI's original model union, formatting and output service all run.
    fn render(document: &Value, store: &Path) -> String {
        let path = store.join("model.json");
        std::fs::write(&path, serde_json::to_vec(document).unwrap()).unwrap();
        let parameter = format!("model={}", path.display());
        let (out, err, code) = super::run(
            &[
                "call",
                "ReportGenerator.generate_report",
                "--param",
                &parameter,
                "--format",
                "json",
            ],
            store,
        );
        assert_eq!(code, 0, "report command: {err}");
        assert!(err.is_empty(), "{err}");
        serde_json::from_str(&out).unwrap()
    }

    /// Compare each source-admitted raw scalar with the same numeric baseline.
    /// A report title alone cannot hide losing nested fields or choosing a later
    /// default-list arm. Numeric-looking declared text stays visible verbatim.
    fn equivalent_inputs(
        tag: &str,
        document: Value,
        title: &str,
        text: &str,
        inputs: &[(&str, Value)],
    ) {
        let store = store(tag);
        let expected = render(&document, &store);
        assert!(expected.contains(title), "wrong baseline model: {title}");
        assert!(expected.contains(text), "declared text changed: {text}");
        for (pointer, value) in inputs {
            let mut supplied = document.clone();
            *supplied.pointer_mut(pointer).unwrap() = value.clone();
            let actual = render(&supplied, &store);
            assert!(actual.contains(title), "wrong model for {pointer}={value}");
            assert_eq!(actual, expected, "changed report for {pointer}={value}");
        }
        std::fs::remove_dir_all(store).unwrap();
    }

    #[test]
    fn profections_report_preserves_admitted_integer_scalars() {
        let mut document: Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../validation/references/reference-report/profections.input.json"
        )))
        .unwrap();
        // This is plain str in the declaration, not a parsed calendar field.
        document["current"]["year_start"] = json!("00035");
        equivalent_inputs(
            "profections",
            document,
            "Annual Profections",
            "00035",
            &[
                ("/current/age", json!("35")),
                ("/current/age", json!("3_5.0")),
                ("/current/age", json!(35.0)),
                ("/years/0/age", json!("32")),
                ("/current/house", json!("12")),
                ("/years/0/house", json!("9")),
            ],
        );
    }

    #[test]
    fn firdaria_report_preserves_admitted_boolean_and_integer_scalars() {
        let mut document: Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../validation/references/reference-report/firdaria.input.json"
        )))
        .unwrap();
        // Period lord is an unrestricted str, independently of numeric fields.
        document["current"]["lord"] = json!("00031");
        equivalent_inputs(
            "firdaria",
            document,
            "Firdaria",
            "00031",
            &[
                ("/is_diurnal", json!("TrUe")),
                ("/is_diurnal", json!(1)),
                ("/current/age_start", json!("3_1.0")),
                ("/current/age_end", json!("40")),
                ("/current/years", json!("9")),
                ("/periods/0/years", json!("10")),
                ("/periods/0/age_start", json!("0")),
            ],
        );
    }

    #[test]
    fn horary_report_preserves_admitted_optional_numeric_scalars() {
        let mut document: Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../validation/references/reference-report/horary.input.json"
        )))
        .unwrap();
        document["querent"]["essential_dignity"] = json!("00023");
        equivalent_inputs(
            "horary",
            document,
            "Horary Indicators",
            "00023",
            &[
                ("/ascendant_degree", json!(" \t2_3.623748696555452\n")),
                ("/querent/ruler_retrograde", json!("off")),
                ("/querent/ruler_retrograde", json!(0)),
                ("/quesited/ruler_retrograde", json!("TrUe")),
                ("/quesited/ruler_retrograde", json!(1)),
                ("/querent/house", json!("1")),
                ("/querent/house", json!(true)),
                ("/quesited/house", json!(7.0)),
                ("/querent/ruler_house_number", json!("11")),
                ("/quesited/ruler_house_number", json!("5")),
            ],
        );
    }

    #[test]
    fn technique_numeric_rereads_preserve_invalid_and_empty_union_fallback() {
        let store = store("fallback");
        let expected = render(&json!({}), &store);
        assert!(expected.contains("Mutual Receptions"));
        for (source, pointer, invalid) in [
            (
                include_str!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../validation/references/reference-report/profections.input.json"
                )),
                "/current/age",
                json!("35.5"),
            ),
            (
                include_str!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../validation/references/reference-report/profections.input.json"
                )),
                "/current/age",
                Value::Null,
            ),
            (
                include_str!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../validation/references/reference-report/profections.input.json"
                )),
                "/current/house",
                json!("12.5"),
            ),
            (
                include_str!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../validation/references/reference-report/profections.input.json"
                )),
                "/current/sign",
                json!("35"),
            ),
            (
                include_str!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../validation/references/reference-report/firdaria.input.json"
                )),
                "/is_diurnal",
                json!("2"),
            ),
            (
                include_str!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../validation/references/reference-report/horary.input.json"
                )),
                "/ascendant_degree",
                json!("not-a-degree"),
            ),
        ] {
            let mut supplied: Value = serde_json::from_str(source).unwrap();
            *supplied.pointer_mut(pointer).unwrap() = invalid;
            assert_eq!(render(&supplied, &store), expected, "{pointer}");
        }
        // Optional null remains admitted by the earlier horary arm.
        let mut optional: Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../validation/references/reference-report/horary.input.json"
        )))
        .unwrap();
        optional["ascendant_degree"] = Value::Null;
        optional["querent"]["ruler_retrograde"] = Value::Null;
        assert!(render(&optional, &store).contains("Horary Indicators"));
        std::fs::remove_dir_all(store).unwrap();
    }

    #[test]
    fn technique_reports_keep_unrestricted_signed_house_metadata() {
        let store = store("signed-house");
        for (source, title, pointers) in [
            (
                include_str!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../validation/references/reference-report/profections.input.json"
                )),
                "Annual Profections",
                &["/current/house", "/years/0/house"][..],
            ),
            (
                include_str!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../validation/references/reference-report/horary.input.json"
                )),
                "Horary Indicators",
                &[
                    "/querent/house",
                    "/quesited/house",
                    "/querent/ruler_house_number",
                    "/quesited/ruler_house_number",
                ][..],
            ),
        ] {
            let original: Value = serde_json::from_str(source).unwrap();
            for pointer in pointers {
                for value in [-1_i64, 300] {
                    // These declarations are plain int, independent of the
                    // calculated house-index domain used by their factories.
                    let mut supplied = original.clone();
                    *supplied.pointer_mut(pointer).unwrap() = json!(value);
                    let expected = render(&supplied, &store);
                    assert!(
                        expected.contains(title),
                        "wrong model for {pointer}={value}"
                    );
                    assert!(
                        expected.contains(&value.to_string()),
                        "lost metadata {pointer}={value}"
                    );
                    *supplied.pointer_mut(pointer).unwrap() = json!(value.to_string());
                    assert_eq!(render(&supplied, &store), expected, "{pointer}={value}");
                }
            }
        }
        std::fs::remove_dir_all(store).unwrap();
    }

    #[test]
    fn profection_report_rejects_non_classical_lords_through_existing_union() {
        let store = store("profection-literal");
        let original: Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../validation/references/reference-report/profections.input.json"
        )))
        .unwrap();
        let valid = render(&original, &store);
        assert!(valid.contains("Annual Profections"));
        assert!(valid.contains("Moon"));
        let fallback = render(&json!({}), &store);
        assert!(fallback.contains("Mutual Receptions"));
        for pointer in ["/current/lord", "/years/0/lord"] {
            for label in ["Uranus", "moon", " Moon", "", "00031"] {
                let mut supplied = original.clone();
                *supplied.pointer_mut(pointer).unwrap() = json!(label);
                assert_eq!(render(&supplied, &store), fallback, "{pointer}={label:?}");
            }
        }
        let mut null = original.clone();
        null["current"]["lord"] = Value::Null;
        assert_eq!(render(&null, &store), fallback);
        let mut missing = original;
        missing["current"].as_object_mut().unwrap().remove("lord");
        assert_eq!(render(&missing, &store), fallback);
        std::fs::remove_dir_all(store).unwrap();
    }

    #[test]
    fn horary_report_rejects_non_classical_rulers_and_keeps_optional_defaults() {
        let store = store("horary-literal");
        let original: Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../validation/references/reference-report/horary.input.json"
        )))
        .unwrap();
        assert!(render(&original, &store).contains("Horary Indicators"));
        let fallback = render(&json!({}), &store);
        assert!(fallback.contains("Mutual Receptions"));
        for pointer in ["/querent/ruler", "/quesited/ruler"] {
            for label in ["Uranus", "moon", " Moon", "", "00031"] {
                let mut supplied = original.clone();
                *supplied.pointer_mut(pointer).unwrap() = json!(label);
                assert_eq!(render(&supplied, &store), fallback, "{pointer}={label:?}");
            }
        }
        let mut missing = original.clone();
        missing["querent"].as_object_mut().unwrap().remove("ruler");
        missing["quesited"].as_object_mut().unwrap().remove("ruler");
        let expected = render(&missing, &store);
        assert!(expected.contains("Horary Indicators"));
        let mut null = original;
        null["querent"]["ruler"] = Value::Null;
        null["quesited"]["ruler"] = Value::Null;
        assert_eq!(render(&null, &store), expected);
        // This period lord has a separate unrestricted str declaration.
        let mut firdaria: Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../validation/references/reference-report/firdaria.input.json"
        )))
        .unwrap();
        firdaria["current"]["lord"] = json!("Uranus");
        let report = render(&firdaria, &store);
        assert!(report.contains("Firdaria"));
        assert!(report.contains("Uranus"));
        std::fs::remove_dir_all(store).unwrap();
    }
}

#[test]
fn call_drawer_point_settings_preserve_admitted_scalar_values() {
    let store = std::env::temp_dir().join(format!(
        "kerykeion-point-settings-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&store).unwrap();
    let chart_path = store.join("chart.json");
    std::fs::write(
        &chart_path,
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../validation/references/reference-report/single_natal.input.json"
        )),
    )
    .unwrap();
    let chart_parameter = format!("chart_data={}", chart_path.display());
    let original = serde_json::to_value(
        kerykeion_core::configuration::chart_settings::default_celestial_points_settings(),
    )
    .unwrap();
    let invoke = |settings: &serde_json::Value| {
        let parameter = format!("celestial_points_settings={settings}");
        run(
            &[
                "call",
                "ChartDrawer.generate_svg_string",
                "--param",
                &chart_parameter,
                "--param",
                &parameter,
                "-f",
                "text",
            ],
            &store,
        )
    };
    let (expected, err, code) = invoke(&original);
    assert_eq!(code, 0, "numeric point baseline: {err}");
    assert!(err.is_empty(), "{err}");
    assert!(expected.contains("<svg"));
    for field in ["id", "element_points"] {
        let mut supplied = original.clone();
        let value = supplied[0][field].as_i64().unwrap();
        supplied[0][field] = serde_json::json!(value.to_string());
        let (actual, err, code) = invoke(&supplied);
        assert_eq!(code, 0, "admitted {field}: {err}");
        assert!(err.is_empty(), "{err}");
        assert!(actual == expected, "SVG changed for {field}");
    }
    let mut numeric = original.clone();
    numeric[0]["is_active"] = serde_json::json!(true);
    let (expected, err, code) = invoke(&numeric);
    assert_eq!(code, 0, "activity baseline: {err}");
    assert!(err.is_empty(), "{err}");
    for raw in [serde_json::json!("TrUe"), serde_json::json!(1)] {
        let mut supplied = numeric.clone();
        supplied[0]["is_active"] = raw.clone();
        let (actual, err, code) = invoke(&supplied);
        assert_eq!(code, 0, "admitted activity {raw}: {err}");
        assert!(err.is_empty(), "{err}");
        assert!(actual == expected, "SVG changed for {raw}");
    }
    let mut invalid = original;
    invalid[0]["element_points"] = serde_json::json!("50.5");
    let (_, err, code) = invoke(&invalid);
    assert_eq!(code, 4);
    assert!(err.contains("0.element_points"), "{err}");
    std::fs::remove_dir_all(store).unwrap();
}

#[test]
fn call_drawer_point_settings_validate_before_later_color_materialization() {
    let store = std::env::temp_dir().join(format!(
        "kerykeion-point-settings-stage-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&store).unwrap();
    let chart_path = store.join("chart.json");
    std::fs::write(
        &chart_path,
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../validation/references/reference-report/single_natal.input.json"
        )),
    )
    .unwrap();
    let chart_parameter = format!("chart_data={}", chart_path.display());
    let mut points = serde_json::to_value(
        kerykeion_core::configuration::chart_settings::default_celestial_points_settings(),
    )
    .unwrap();
    points[0]["is_active"] = serde_json::Value::Null;
    let point_parameter = format!("celestial_points_settings={points}");
    // dict coercion permits raw numeric inks. The separate drawer materializer
    // would reject this later; TypedDict field validation must run before it.
    let (out, err, code) = run(
        &[
            "call",
            "ChartDrawer.generate_svg_string",
            "--param",
            &chart_parameter,
            "--param",
            "colors_settings={\"paper_0\":4}",
            "--param",
            &point_parameter,
            "-f",
            "text",
        ],
        &store,
    );
    assert_eq!(code, 4);
    assert!(out.is_empty());
    assert!(err.contains("0.is_active"), "wrong validation stage: {err}");
    assert!(!err.contains("string inks"));
    assert!(!err.contains("invalid point-setting document"));
    std::fs::remove_dir_all(store).unwrap();
}

#[test]
fn call_drawer_aspect_settings_preserve_admitted_scalar_values() {
    let store = std::env::temp_dir().join(format!(
        "kerykeion-aspect-settings-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&store).unwrap();
    let chart_path = store.join("chart.json");
    std::fs::write(
        &chart_path,
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../validation/references/reference-report/single_natal.input.json"
        )),
    )
    .unwrap();
    let chart_parameter = format!("chart_data={}", chart_path.display());
    let mut original = serde_json::to_value(
        kerykeion_core::configuration::chart_settings::default_chart_aspects_settings(),
    )
    .unwrap();
    original[0]["orb"] = serde_json::json!(12.5);
    let invoke = |settings: &serde_json::Value| {
        let parameter = format!("aspects_settings={settings}");
        run(
            &[
                "call",
                "ChartDrawer.generate_svg_string",
                "--param",
                &chart_parameter,
                "--param",
                &parameter,
                "-f",
                "text",
            ],
            &store,
        )
    };
    let (expected, err, code) = invoke(&original);
    assert_eq!(code, 0, "aspect baseline: {err}");
    assert!(err.is_empty(), "{err}");
    assert!(expected.contains("<svg"));
    for (field, raw) in [
        ("degree", serde_json::json!("0")),
        ("is_major", serde_json::json!("TrUe")),
        ("is_major", serde_json::json!(1)),
        ("orb", serde_json::json!("1_2.5")),
    ] {
        let mut supplied = original.clone();
        supplied[0][field] = raw;
        let (actual, err, code) = invoke(&supplied);
        assert_eq!(code, 0, "admitted {field}: {err}");
        assert!(err.is_empty(), "{err}");
        assert!(actual == expected, "SVG changed for {field}");
    }
    let mut invalid = original;
    invalid[0]["degree"] = serde_json::json!("0.5");
    let (_, err, code) = invoke(&invalid);
    assert_eq!(code, 4);
    assert!(err.contains("0.degree"), "{err}");
    std::fs::remove_dir_all(store).unwrap();
}

#[test]
fn call_drawer_aspect_settings_validate_before_later_color_materialization() {
    let store = std::env::temp_dir().join(format!(
        "kerykeion-aspect-settings-stage-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&store).unwrap();
    let chart_path = store.join("chart.json");
    std::fs::write(
        &chart_path,
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../validation/references/reference-report/single_natal.input.json"
        )),
    )
    .unwrap();
    let chart_parameter = format!("chart_data={}", chart_path.display());
    let mut aspects = serde_json::to_value(
        kerykeion_core::configuration::chart_settings::default_chart_aspects_settings(),
    )
    .unwrap();
    aspects[0]["orb"] = serde_json::Value::Null;
    let parameter = format!("aspects_settings={aspects}");
    let (out, err, code) = run(
        &[
            "call",
            "ChartDrawer.generate_svg_string",
            "--param",
            &chart_parameter,
            "--param",
            "colors_settings={\"paper_0\":4}",
            "--param",
            &parameter,
            "-f",
            "text",
        ],
        &store,
    );
    assert_eq!(code, 4);
    assert!(out.is_empty());
    assert!(err.contains("0.orb"), "wrong validation stage: {err}");
    assert!(!err.contains("string inks"));
    assert!(!err.contains("invalid aspect-setting document"));
    std::fs::remove_dir_all(store).unwrap();
}

#[test]
fn call_drawer_aspect_palette_preserves_wide_degrees_in_actual_dual_list() {
    let store = std::env::temp_dir().join(format!(
        "kerykeion-aspect-settings-wide-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&store).unwrap();
    let chart_path = store.join("chart.json");
    let mut chart: serde_json::Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../validation/references/reference-report/dual_transit.input.json"
    )))
    .unwrap();
    // The list chooses its symbol by the configured name/degree pair, rather
    // than the recorded calculation angle. Keep one actual stored aspect.
    let mut aspect = chart["aspects"][0].clone();
    assert!(aspect.is_object());
    aspect["aspect"] = serde_json::json!("conjunction");
    chart["aspects"] = serde_json::json!([aspect]);
    std::fs::write(&chart_path, serde_json::to_vec(&chart).unwrap()).unwrap();
    let chart_parameter = format!("chart_data={}", chart_path.display());
    for degree in [-2_147_483_649_i64, 2_147_483_648] {
        let settings = serde_json::json!([{"degree":degree.to_string(),"name":"conjunction","is_major":"TrUe","color":"#123456"}]);
        let parameter = format!("aspects_settings={settings}");
        let (out, err, code) = run(
            &[
                "call",
                "ChartDrawer.generate_svg_string",
                "--param",
                &chart_parameter,
                "--param",
                &parameter,
                "--param",
                "style=classic",
                "-f",
                "text",
            ],
            &store,
        );
        assert_eq!(code, 0, "wide display degree {degree}: {err}");
        assert!(err.is_empty(), "{err}");
        assert!(
            out.contains(&format!("xlink:href='#orb{degree}'")),
            "display degree was narrowed or omitted"
        );
    }
    std::fs::remove_dir_all(store).unwrap();
}
