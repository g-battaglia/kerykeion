//! Callable chart data, renderers, reports and model-document presentation.

use super::*;

#[test]
fn call_chart_data_quintet_runs_with_format_roles() {
    // The chart-data quintet runs the real factory over the read-only
    // store: the generic dispatcher takes `-s`/`-S` plus the required
    // `--param chart_type=`, the convenience entries their own slot
    // names, and only given `--param` values travel. Each convenience
    // entry agrees byte-for-byte with the generic dispatcher on
    // matched params (the synastry entry keeps the pin's
    // `include_relationship_score=True` default). Emission follows the
    // pinned `rendering.render` over chart-data models: the library
    // report, the flat model JSON, the `to_context` xml body and the
    // real wheel svg.
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    write_recipe(
        &store,
        "bob",
        &serde_json::json!({
            "name": "Bob",
            "date": "1988-08-22",
            "time": "14:30",
            "lat": 45.5,
            "lng": 9.2,
            "tz_str": "Europe/Rome",
        }),
    );
    for (call_line, chart_type, subject_key) in [
        (
            "call ChartDataFactory.create_natal_chart_data -s ada -f json",
            "Natal",
            "subject",
        ),
        (
            "call ChartDataFactory.create_chart_data -s ada --param chart_type=Natal -f json",
            "Natal",
            "subject",
        ),
        (
            "call ChartDataFactory.create_synastry_chart_data -s ada -S bob -f json",
            "Synastry",
            "first_subject",
        ),
        (
            "call ChartDataFactory.create_transit_chart_data -s ada -S bob -f json",
            "Transit",
            "first_subject",
        ),
        (
            "call ChartDataFactory.create_progression_chart_data -s ada -S bob -f json",
            "Progression",
            "first_subject",
        ),
    ] {
        let outcome = run_store(call_line, &store);
        assert_eq!(outcome.code, EXIT_OK, "{call_line}: {}", outcome.stderr);
        let payload: serde_json::Value =
            serde_json::from_str(&outcome.stdout).expect("json payload");
        if call_line == "call ChartDataFactory.create_natal_chart_data -s ada -f json" {
            // Public nested models retain declared nulls, just like a direct
            // subject dump. The ordinary natal request supplies no custom epoch
            // or fixed-star magnitude; no numerical expected values are needed.
            for field in ["custom_ayanamsa_t0", "custom_ayanamsa_ayan_t0"] {
                assert_eq!(
                    payload["subject"].get(field),
                    Some(&serde_json::Value::Null),
                    "nested natal public field {field}"
                );
            }
            assert_eq!(
                payload["subject"]["sun"].get("magnitude"),
                Some(&serde_json::Value::Null),
                "nested natal point public magnitude"
            );
        }
        if call_line != "call ChartDataFactory.create_natal_chart_data -s ada -f json" {
            // The remaining existing rows retain the same declared subject
            // nulls. Both dual subjects are ordinary tropical dated models.
            let subject_keys: &[&str] = if chart_type == "Natal" {
                &["subject"]
            } else {
                &["first_subject", "second_subject"]
            };
            for subject_key in subject_keys {
                for field in ["custom_ayanamsa_t0", "custom_ayanamsa_ayan_t0"] {
                    assert_eq!(
                        payload[subject_key].get(field),
                        Some(&serde_json::Value::Null),
                        "{call_line}: nested {subject_key} public field {field}"
                    );
                }
                assert_eq!(
                    payload[subject_key]["sun"].get("magnitude"),
                    Some(&serde_json::Value::Null),
                    "{call_line}: nested {subject_key} point public magnitude"
                );
            }
            if matches!(chart_type, "Transit" | "Progression") {
                assert_eq!(
                    payload.get("relationship_score"),
                    Some(&serde_json::Value::Null),
                    "{call_line}: declared absent relationship score"
                );
            }
        }
        assert_eq!(
            payload.get("chart_type").and_then(|kind| kind.as_str()),
            Some(chart_type),
            "{call_line}: {}",
            outcome.stdout
        );
        assert!(
            payload
                .get("aspects")
                .and_then(|aspects| aspects.as_array())
                .is_some_and(|aspects| !aspects.is_empty()),
            "{call_line}: {}",
            outcome.stdout
        );
        assert!(
            payload.get(subject_key).is_some()
                && payload.get("element_distribution").is_some()
                && payload.get("quality_distribution").is_some(),
            "{call_line}: {}",
            outcome.stdout
        );
        assert!(outcome.stderr.is_empty(), "{call_line}: {}", outcome.stderr);
    }
    // The generic declaration's second subject is Optional with default None.
    // Its already-coerced explicit None must retain the omitted Natal result.
    let omitted = run_store(
        "call ChartDataFactory.create_chart_data -s ada --param chart_type=Natal -f json",
        &store,
    );
    let explicit_none = run_store(
        "call ChartDataFactory.create_chart_data -s ada --param chart_type=Natal --param second_subject=None -f json",
        &store,
    );
    assert_eq!(omitted.code, EXIT_OK, "{}", omitted.stderr);
    assert_eq!(explicit_none.code, EXIT_OK, "{}", explicit_none.stderr);
    assert!(omitted.stderr.is_empty());
    assert!(explicit_none.stderr.is_empty());
    assert_eq!(explicit_none.stdout, omitted.stdout);
    // The synastry convenience entry scores by default, like the pin;
    // the generic dispatcher stays opt-in.
    let outcome = run_store(
        "call ChartDataFactory.create_synastry_chart_data -s ada -S bob -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "synastry: {}", outcome.stderr);
    assert!(
        outcome.stdout.contains("\"relationship_score\": {"),
        "{}",
        outcome.stdout
    );
    let outcome = run_store(
        "call ChartDataFactory.create_chart_data -s ada -S bob --param chart_type=Synastry -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "generic: {}", outcome.stderr);
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&outcome.stdout)
            .expect("generic synastry JSON")
            .get("relationship_score"),
        Some(&serde_json::Value::Null),
        "{}",
        outcome.stdout
    );
    // Each convenience entry matches the generic dispatcher on agreed
    // spellings, JSON included.
    for (convenience_line, generic_line) in [
        (
            "call ChartDataFactory.create_natal_chart_data -s ada -f json",
            "call ChartDataFactory.create_chart_data -s ada --param chart_type=Natal -f json",
        ),
        (
            "call ChartDataFactory.create_synastry_chart_data -s ada -S bob -f json",
            "call ChartDataFactory.create_chart_data -s ada -S bob --param chart_type=Synastry --param include_relationship_score=true -f json",
        ),
        (
            "call ChartDataFactory.create_transit_chart_data -s ada -S bob -f json",
            "call ChartDataFactory.create_chart_data -s ada -S bob --param chart_type=Transit -f json",
        ),
        (
            "call ChartDataFactory.create_progression_chart_data -s ada -S bob -f json",
            "call ChartDataFactory.create_chart_data -s ada -S bob --param chart_type=Progression -f json",
        ),
    ] {
        let convenience = run_store(convenience_line, &store);
        let generic = run_store(generic_line, &store);
        assert_eq!(
            convenience.code, EXIT_OK,
            "{convenience_line}: {}",
            convenience.stderr
        );
        assert_eq!(generic.code, EXIT_OK, "{generic_line}: {}", generic.stderr);
        assert_eq!(convenience.stdout, generic.stdout, "same payload");
    }
    // Only given `--param` values travel: the point filter narrows the
    // resolved set, and the distribution options ride along.
    let outcome = run_store(
        "call ChartDataFactory.create_natal_chart_data -s ada --param active_points=Sun,Moon --param distribution_method=pure_count -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "params: {}", outcome.stderr);
    let payload: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    let points = payload
        .get("active_points")
        .and_then(|points| points.as_array())
        .expect("active points");
    assert!(
        !points.is_empty()
            && points.iter().all(|point| {
                point
                    .as_str()
                    .is_some_and(|name| name == "Sun" || name == "Moon")
            }),
        "{}",
        outcome.stdout
    );
    // Text is the library report, xml the `to_context` body, svg the
    // real wheel; the envelope wraps the JSON payload.
    let outcome = run_store(
        "call ChartDataFactory.create_natal_chart_data -s ada -f text",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "text: {}", outcome.stderr);
    assert!(
        outcome.stdout.contains("Natal Chart Report"),
        "{}",
        outcome.stdout
    );
    let outcome = run_store(
        "call ChartDataFactory.create_synastry_chart_data -s ada -S bob -f text",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "dual text: {}", outcome.stderr);
    assert!(
        outcome.stdout.contains("Synastry Report"),
        "{}",
        outcome.stdout
    );
    let outcome = run_store(
        "call ChartDataFactory.create_natal_chart_data -s ada -f xml",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "xml: {}", outcome.stderr);
    assert!(
        outcome.stdout.contains("<chart_analysis"),
        "{}",
        outcome.stdout
    );
    let outcome = run_store(
        "call ChartDataFactory.create_synastry_chart_data -s ada -S bob -f svg",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "svg: {}", outcome.stderr);
    assert!(outcome.stdout.contains("<svg"), "{}", outcome.stdout);
    let outcome = run_store(
        "call ChartDataFactory.create_natal_chart_data -s ada -f json --envelope",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "envelope: {}", outcome.stderr);
    assert!(outcome.stdout.contains("\"data\""), "{}", outcome.stdout);
    // A second-subject model document binds the `-S` slot exactly like
    // the profile (the pin's file-backed model coercion).
    let docs = store.join("docs");
    std::fs::create_dir_all(&docs).expect("docs dir is creatable");
    let bob_doc = docs.join("bob.json");
    let outcome = run_store(
        &format!(
            "call AstrologicalSubjectFactory.from_birth_data --param name=Bob --param year=1988 --param month=8 --param day=22 --param hour=14 --param minute=30 --param lat=45.5 --param lng=9.2 --param tz_str=Europe/Rome --param online=false -f json -o {}",
            bob_doc.display()
        ),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "bob doc: {}", outcome.stderr);
    let outcome = run_store(
        &format!(
            "call ChartDataFactory.create_synastry_chart_data -s ada --param second_subject={} -f json",
            bob_doc.display()
        ),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "doc slot: {}", outcome.stderr);
    let from_doc = outcome.stdout.clone();
    let outcome = run_store(
        "call ChartDataFactory.create_synastry_chart_data -s ada -S bob -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "profile slot: {}", outcome.stderr);
    assert_eq!(from_doc, outcome.stdout, "document slot matches -S");
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn call_chart_data_refusals_keep_exit_roles() {
    // Required arguments use their declaration order and TypeError;
    // an unknown chart type still names the valid literals
    // (exit 4, like the pin's missing-argument/coercion arms);
    // Composite/return class mismatches retain the Source application's
    // KerykeionException and its application role (exit 5);
    // unknown params, bad options and `--param` model documents refuse
    // as invalid input (exit 4).
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    write_recipe(
        &store,
        "bob",
        &serde_json::json!({
            "name": "Bob",
            "date": "1988-08-22",
            "time": "14:30",
            "lat": 45.5,
            "lng": 9.2,
            "tz_str": "Europe/Rome",
        }),
    );
    let outcome = run_store(
        "call ChartDataFactory.create_natal_chart_data -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome
            .stderr
            .contains("ChartDataFactory.create_natal_chart_data() missing 1 required positional argument: 'subject'"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call ChartDataFactory.create_synastry_chart_data -s ada -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome.stderr.contains(
            "ChartDataFactory.create_synastry_chart_data() missing 1 required positional argument: 'second_subject'"
        ),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call ChartDataFactory.create_chart_data -s ada -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome.stderr.contains("ChartDataFactory.create_chart_data() missing 1 required positional argument: 'chart_type'"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call ChartDataFactory.create_chart_data -s ada --param chart_type=Foo -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome.stderr.contains("is not a valid choice"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call ChartDataFactory.create_chart_data -s ada --param chart_type=Composite -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_KERYKEION);
    assert!(
        outcome
            .stderr
            .contains("First subject must be a CompositeSubjectModel for Composite charts."),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call ChartDataFactory.create_chart_data -s ada -S bob --param chart_type=DualReturnChart -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_KERYKEION);
    assert!(
        outcome.stderr.contains("Second subject must be a PlanetReturnModel for DualReturnChart charts. Build it with PlanetaryReturnFactory (e.g. next_return_from_date)."),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call ChartDataFactory.create_natal_chart_data -s ada --param bogus=1 -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome.stderr.contains("is not a parameter of"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call ChartDataFactory.create_natal_chart_data -s ada --param axis_orb_limit=0 -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome
            .stderr
            .contains("--axis-orb-limit must be a positive number."),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call ChartDataFactory.create_natal_chart_data -s ada --param distribution_method=weird -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome.stderr.contains("is not a valid choice"),
        "{}",
        outcome.stderr
    );
    let doc = store.join("subject-doc.json");
    std::fs::write(&doc, r#"{"name": "Doc"}"#).expect("doc fixture");
    let outcome = run_store(
        &format!(
            "call ChartDataFactory.create_natal_chart_data --param subject={} -f json",
            doc.display()
        ),
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome.stderr.contains(&format!(
            "{} matches none of ['AstrologicalSubjectModel', 'CompositeSubjectModel', 'PlanetReturnModel']",
            kerykeion_core::foundation::utilities::python_repr_str(&doc.to_string_lossy())
        )),
        "{}",
        outcome.stderr
    );
    // A subject model document binds the slot exactly like the `-s`
    // profile (the pin's file-backed model coercion).
    let docs = store.join("docs");
    std::fs::create_dir_all(&docs).expect("docs dir is creatable");
    let ada_doc = docs.join("ada.json");
    let outcome = run_store(
        &format!(
            "call AstrologicalSubjectFactory.from_birth_data --param name=Ada --param year=1990 --param month=7 --param day=15 --param hour=10 --param minute=30 --param lat=41.9 --param lng=12.5 --param tz_str=Europe/Rome --param online=false -f json -o {}",
            ada_doc.display()
        ),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "ada doc: {}", outcome.stderr);
    let outcome = run_store(
        &format!(
            "call ChartDataFactory.create_natal_chart_data --param subject={} -f json",
            ada_doc.display()
        ),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "doc slot: {}", outcome.stderr);
    let from_doc = outcome.stdout.clone();
    let outcome = run_store(
        "call ChartDataFactory.create_natal_chart_data -s ada -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "profile slot: {}", outcome.stderr);
    assert_eq!(from_doc, outcome.stdout, "document slot matches -s");
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn call_drawer_septet_draws_from_chart_data_documents() {
    // The drawer septet builds its instance from the required
    // `--param chart_data=` model-document JSON file (a flat dump, as
    // the `create_*_chart_data` targets write with `-f json`) plus only
    // the given init `--param` values; the method runs on only the
    // given method `--param` values. The string methods emit the drawn
    // document (text carries it, JSON the quoted string, xml the
    // pinned `str` refusal); the file methods write to disk and emit
    // the pin's `None` payload; `set_up_theme` validates and emits the
    // same `None` payload.
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    let docs = store.join("docs");
    std::fs::create_dir_all(&docs).expect("docs dir is creatable");
    let natal_doc = docs.join("natal.json");
    let outcome = run_store(
        &format!(
            "call ChartDataFactory.create_natal_chart_data -s ada -f json -o {}",
            natal_doc.display()
        ),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "natal doc: {}", outcome.stderr);
    let chart_param = format!("--param chart_data={}", natal_doc.display());
    // The full string over text/json, with the init style and the
    // method minify/title knobs travelling.
    for format in ["text", "json"] {
        let outcome = run_store(
            &format!(
                "call ChartDrawer.generate_svg_string {chart_param} -f {format} --param style=classic --param minify=true"
            ),
            &store,
        );
        assert_eq!(outcome.code, EXIT_OK, "{format}: {}", outcome.stderr);
        assert!(
            outcome.stdout.contains("<svg"),
            "{format}: {}",
            outcome.stdout
        );
        assert!(outcome.stderr.is_empty(), "{format}: {}", outcome.stderr);
    }
    let outcome = run_store(
        &format!("call ChartDrawer.generate_svg_string {chart_param} -f json"),
        &store,
    );
    let payload: serde_json::Value =
        serde_json::from_str(&outcome.stdout).expect("quoted svg string");
    assert!(
        payload.as_str().is_some_and(|svg| svg.contains("<svg")),
        "{}",
        outcome.stdout
    );
    // Wheel-only and grid-only strings. (Dual documents deserialize
    // into 68 KB+ structs, which need more than the 2 MiB debug
    // test-thread stack, so the dual `*_only` documents and the dual
    // full string are covered over the real binary in `call_smoke.rs`;
    // the 8 MiB main thread draws them fine, like every format here.)
    for method in [
        "generate_wheel_only_svg_string",
        "generate_aspect_grid_only_svg_string",
    ] {
        let outcome = run_store(
            &format!("call ChartDrawer.{method} {chart_param} -f text"),
            &store,
        );
        assert_eq!(outcome.code, EXIT_OK, "{method}: {}", outcome.stderr);
        assert!(
            outcome.stdout.contains("<svg"),
            "{method}: {}",
            outcome.stdout
        );
    }
    // Xml names the pinned `str` refusal, like the pin's `to_context`.
    let outcome = run_store(
        &format!("call ChartDrawer.generate_svg_string {chart_param} -f xml"),
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome.stderr.contains("Unsupported model type: str"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        &format!("call ChartDrawer.generate_svg_string {chart_param} -f svg"),
        &store,
    );
    assert_eq!(outcome.code, EXIT_KERYKEION);
    assert!(
        outcome
            .stderr
            .contains("SVG output needs a chart-data model")
    );
    // `set_up_theme` validates the spelling and emits `None`.
    let outcome = run_store(
        &format!("call ChartDrawer.set_up_theme {chart_param} --param theme=dark -f text"),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "theme: {}", outcome.stderr);
    assert_eq!(outcome.stdout, "null\n", "{}", outcome.stdout);
    // The file methods write into the given directory and emit `None`
    // (an `svg` format still names the pinned chart-model refusal,
    // like the pin rendering the `None` return).
    let out_dir = store.join("charts");
    std::fs::create_dir_all(&out_dir).expect("charts dir is creatable");
    for (method, stem) in [
        ("save_svg", "full"),
        ("save_wheel_only_svg_file", "wheel"),
        ("save_aspect_grid_only_svg_file", "grid"),
    ] {
        let outcome = run_store(
            &format!(
                "call ChartDrawer.{method} {chart_param} --param output_path={} --param filename={stem} -f text",
                out_dir.display(),
            ),
            &store,
        );
        assert_eq!(outcome.code, EXIT_OK, "{method}: {}", outcome.stderr);
        assert_eq!(outcome.stdout, "null\n", "{method}: {}", outcome.stdout);
    }
    let written: Vec<_> = std::fs::read_dir(&out_dir)
        .expect("charts dir exists")
        .filter_map(|entry| entry.ok())
        .collect();
    assert_eq!(written.len(), 3, "three files written");
    // The constructor refusals keep their exit roles: a missing
    // document, an unknown path, a non-chart-data document, a bad
    // theme literal and a mistyped method override.
    let outcome = run_store("call ChartDrawer.generate_svg_string -f json", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome.stderr.contains(
            "ChartDrawer.__init__() missing 1 required positional argument: 'chart_data'"
        ),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call ChartDrawer.generate_svg_string --param chart_data=nope.json -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome.stderr.contains("matches none of"),
        "{}",
        outcome.stderr
    );
    let bad_doc = docs.join("bad.json");
    std::fs::write(&bad_doc, "[1, 2]").expect("bad doc is writable");
    let outcome = run_store(
        &format!(
            "call ChartDrawer.generate_svg_string --param chart_data={} -f json",
            bad_doc.display()
        ),
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome.stderr.contains(&format!(
            "{} matches none of ['SingleChartDataModel', 'DualChartDataModel']",
            kerykeion_core::foundation::utilities::python_repr_str(&bad_doc.to_string_lossy())
        )),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        &format!("call ChartDrawer.generate_svg_string {chart_param} --param theme=nope -f json"),
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome.stderr.contains("is not a valid choice"),
        "{}",
        outcome.stderr
    );
    // The movement flag threads into the drawer's separating dash
    // (classic `5 3.2`, modern core `1.5 1`): both spellings draw.
    for movement in ["true", "false"] {
        let outcome = run_store(
            &format!(
                "call ChartDrawer.generate_svg_string {chart_param} --param show_aspect_movement={movement} -f json"
            ),
            &store,
        );
        assert_eq!(outcome.code, EXIT_OK, "{movement}: {}", outcome.stderr);
        let payload: serde_json::Value =
            serde_json::from_str(&outcome.stdout).expect("quoted svg string");
        assert!(
            payload.as_str().is_some_and(|svg| svg.contains("<svg")),
            "{movement}: {}",
            outcome.stdout
        );
    }
    let outcome = run_store(
        &format!("call ChartDrawer.generate_svg_string {chart_param} --param style=fancy -f json"),
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(outcome.stderr.contains("chart style"), "{}", outcome.stderr);
    // A `-s` has no slot on a model-init target, like the pin.
    let outcome = run_store(
        &format!("call ChartDrawer.generate_svg_string -s ada {chart_param} -f json"),
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome.stderr.contains("-s is not used here"),
        "{}",
        outcome.stderr
    );
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn call_report_links_configured_catalog_for_returned_report_string() {
    let store = test_store();
    // This is existing source-owned input, with no new astronomical fixture.
    let mut document: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../../validation/references/reference-report/subject_enriched.input.json"
    ))
    .expect("owned subject input");
    let catalog = CliBackend::for_current_request()
        .expect("selected backend")
        .discovery_catalog()
        .expect("configured catalog metadata");
    let entry = catalog
        .iter()
        .find(|entry| entry.constellation.is_some())
        .expect("a named constellation in the configured catalog");
    let mut star = document["sun"].clone();
    star["name"] = serde_json::Value::String(entry.name.clone());
    document["fixed_stars"] = serde_json::json!([star]);
    let model = store.join("catalog-report.json");
    std::fs::write(&model, serde_json::to_vec(&document).unwrap()).expect("isolated model");
    for method in ["generate_report", "print_report"] {
        let outcome = run_store(
            &format!(
                "call ReportGenerator.{method} --param model={} -f text",
                model.display()
            ),
            &store,
        );
        assert_eq!(outcome.code, EXIT_OK, "{}", outcome.stderr);
        assert!(
            outcome.stdout.contains("Constellation"),
            "missing configured metadata column"
        );
        assert!(
            outcome
                .stdout
                .contains(entry.constellation.as_deref().unwrap())
        );
    }
    let outcome = run_store(
        &format!(
            "call ReportGenerator.generate_report --param model={} -f json",
            model.display()
        ),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "{}", outcome.stderr);
    let report = serde_json::from_str::<String>(&outcome.stdout).expect("returned report string");
    assert!(report.contains("Constellation"));
    assert!(report.contains(entry.constellation.as_deref().unwrap()));
    std::fs::remove_dir_all(store).expect("remove isolated model");
}

#[test]
fn call_report_pair_renders_model_documents() {
    // The report pair builds its instance from the required `--param
    // model=` model-document JSON file plus the init aspect knobs, and
    // the method runs on the method knob overrides. `generate_report`
    // returns a string, rendered directly as text or quoted as JSON;
    // XML and SVG refuse that string after the report has been generated.
    // `print_report` prints the same report and emits the
    // pin's `None` payload.
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    let docs = store.join("docs");
    std::fs::create_dir_all(&docs).expect("docs dir is creatable");
    let subject_doc = docs.join("subject.json");
    let outcome = run_store(
        &format!(
            "call AstrologicalSubjectFactory.from_birth_data --param name=Ada --param year=1990 --param month=7 --param day=15 --param hour=10 --param minute=30 --param lat=41.9 --param lng=12.5 --param tz_str=Europe/Rome --param online=false -f json -o {}",
            subject_doc.display()
        ),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "subject doc: {}", outcome.stderr);
    let natal_doc = docs.join("natal.json");
    let outcome = run_store(
        &format!(
            "call ChartDataFactory.create_natal_chart_data -s ada -f json -o {}",
            natal_doc.display()
        ),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "natal doc: {}", outcome.stderr);
    let model_param = format!("--param model={}", subject_doc.display());
    // The subject text report builds the ten-section document, which
    // needs more than the debug test-thread stack: text roles and
    // `print_report` also run over the real binary in
    // `call_smoke.rs::call_drawer_report_strategy_run_over_the_binary`.
    let outcome = run_store(
        &format!("call ReportGenerator.generate_report {model_param} -f json"),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "{}", outcome.stderr);
    let payload: String = serde_json::from_str(&outcome.stdout).expect("report string");
    assert!(payload.contains("Ada"), "{payload}");
    let outcome = run_store(
        &format!("call ReportGenerator.generate_report {model_param} -f xml"),
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "xml: {}", outcome.stderr);
    assert!(outcome.stderr.contains("Unsupported model type: str"));
    // Both subject and chart-data reports return strings, so SVG refuses both.
    for param in [
        &model_param,
        &format!("--param model={}", natal_doc.display()),
    ] {
        let outcome = run_store(
            &format!("call ReportGenerator.generate_report {param} -f svg"),
            &store,
        );
        assert_eq!(outcome.code, EXIT_KERYKEION, "{}", outcome.stderr);
        assert!(
            outcome
                .stderr
                .contains("SVG output needs a chart-data model")
        );
    }
    // `print_report` prints the report and emits `None` (also covered
    // over the real binary in
    // `call_smoke.rs::call_drawer_report_strategy_run_over_the_binary`,
    // like the text roles).
    let outcome = run_store("call ReportGenerator.print_report -f text", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome
            .stderr
            .contains("ReportGenerator.__init__() missing 1 required positional argument: 'model'"),
        "{}",
        outcome.stderr
    );
    // A dominants document renders with the pinned xml refusal.
    let outcome = run_store(
        "call BaseDominantStrategy.build_model --param categories={} -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "dominants: {}", outcome.stderr);
    let dominants_doc = docs.join("dominants.json");
    std::fs::write(&dominants_doc, &outcome.stdout).expect("dominants doc is writable");
    let outcome = run_store(
        &format!(
            "call ReportGenerator.generate_report --param model={} -f xml",
            dominants_doc.display()
        ),
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome.stderr.contains("Unsupported model type: str"),
        "{}",
        outcome.stderr
    );
    // The model refusals keep their exit roles: a missing document, an
    // unknown path and a document that fits no member.
    let outcome = run_store("call ReportGenerator.generate_report -f json", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome
            .stderr
            .contains("ReportGenerator.__init__() missing 1 required positional argument: 'model'"),
        "{}",
        outcome.stderr
    );
    let bad_doc = docs.join("bad.json");
    std::fs::write(&bad_doc, "[1, 2]").expect("bad doc is writable");
    let outcome = run_store(
        &format!(
            "call ReportGenerator.generate_report --param model={} -f json",
            bad_doc.display()
        ),
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(outcome.stdout.is_empty());
    assert_eq!(
        outcome.stderr,
        format!(
            "kerykeion: error: '{}' matches none of ['SingleChartDataModel', 'DualChartDataModel', 'AstrologicalSubjectModel', 'MoonPhaseOverviewModel', 'ProfectionsModel', 'FirdariaModel', 'HoraryIndicatorsModel', 'MutualReceptionsModel', 'DominantsModel', 'ZodiacalReleasingModel']\n",
            bad_doc.display()
        )
    );
    let outcome = run_store(
        &format!(
            "call ReportGenerator.generate_report {model_param} --param max_aspects=many -f json"
        ),
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome.stderr.contains("invalid literal for int()"),
        "{}",
        outcome.stderr
    );
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn call_report_model_document_union_keeps_first_accepting_arm() {
    // The pinned CLI introspect.coerce_value tries each union arm in order
    // and calls that individual model's model_validate_json. The report
    // constructor lists MutualReceptions before Dominants and Releasing;
    // there is no union-wide smart-match selection in this file reader.
    // An invalid receptions field must still allow the later arms to run.
    let store = test_store();
    let docs = store.join("docs");
    std::fs::create_dir_all(&docs).expect("docs dir is creatable");
    for (file, body, model) in [
        (
            "dominants.json",
            r#"{"strategy_name":"base","planets":[],"signs":[]}"#,
            "Mutual Receptions",
        ),
        (
            "receptions.json",
            r#"{"receptions":[]}"#,
            "Mutual Receptions",
        ),
        (
            "releasing.json",
            r#"{"lot":"fortune","lot_sign":"Ari","lot_degree":10.0}"#,
            "Mutual Receptions",
        ),
        ("empty.json", r#"{}"#, "Mutual Receptions"),
        (
            "dominants-after-receptions-refusal.json",
            r#"{"strategy_name":"base","planets":[],"signs":[],"receptions":null}"#,
            "Chart Dominants",
        ),
        (
            "releasing-after-receptions-refusal.json",
            r#"{"lot":"fortune","lot_sign":"Ari","lot_degree":10.0,"receptions":null}"#,
            "Zodiacal Releasing",
        ),
    ] {
        let path = docs.join(file);
        std::fs::write(&path, body).expect("model doc is writable");
        let outcome = run_store(
            &format!(
                "call ReportGenerator.generate_report --param model={} -f text",
                path.display()
            ),
            &store,
        );
        assert_eq!(outcome.code, EXIT_OK, "{file}: {}", outcome.stderr);
        assert!(outcome.stdout.contains(model), "{file}: {}", outcome.stdout);
    }
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn call_chart_data_trio_builds_from_documents() {
    // The composite/return trio builds from `--param` model-document
    // JSON files: the composite entry from the composite document, the
    // return entry from the `-s` natal slot plus the return document,
    // the single-wheel return entry from the return document alone.
    // Emission is the quintet's: report text, flat model JSON, the
    // `to_context` xml body and the real wheel svg. (The composite
    // document deserializes into a 107 KB struct, which needs more
    // than the 2 MiB debug test-thread stack, so the composite and
    // single-wheel happy paths also run over the real binary in
    // `call_smoke.rs::call_chart_data_trio_runs_over_the_binary`.)
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    write_recipe(
        &store,
        "bob",
        &serde_json::json!({
            "name": "Bob",
            "date": "1988-08-22",
            "time": "14:30",
            "lat": 45.5,
            "lng": 9.2,
            "tz_str": "Europe/Rome",
        }),
    );
    let docs = store.join("docs");
    std::fs::create_dir_all(&docs).expect("docs dir is creatable");
    let composite_doc = docs.join("composite.json");
    let outcome = run_store(
        &format!(
            "call CompositeSubjectFactory.get_midpoint_composite_subject_model -s ada -S bob -f json -o {}",
            composite_doc.display()
        ),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "composite doc: {}", outcome.stderr);
    let return_doc = docs.join("return.json");
    let outcome = run_store(
        &format!(
            "call PlanetaryReturnFactory.next_return_from_year -s ada --param online=false --param lng=12.5 --param lat=41.9 --param tz_str=Europe/Rome --param year=2025 --param return_type=Solar -f json -o {}",
            return_doc.display()
        ),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "return doc: {}", outcome.stderr);
    for (call_line, chart_type) in [
        (
            format!(
                "call ChartDataFactory.create_return_chart_data -s ada --param return_subject={} -f json",
                return_doc.display()
            ),
            "DualReturnChart",
        ),
        (
            format!(
                "call ChartDataFactory.create_single_wheel_return_chart_data --param return_subject={} -f json",
                return_doc.display()
            ),
            "SingleReturnChart",
        ),
    ] {
        let outcome = run_store(&call_line, &store);
        assert_eq!(outcome.code, EXIT_OK, "{call_line}: {}", outcome.stderr);
        let payload: serde_json::Value =
            serde_json::from_str(&outcome.stdout).expect("json payload");
        assert_eq!(
            payload.get("chart_type").and_then(|kind| kind.as_str()),
            Some(chart_type),
            "{call_line}: {}",
            outcome.stdout
        );
        assert!(outcome.stderr.is_empty(), "{call_line}: {}", outcome.stderr);
        let text_line = call_line.replace("-f json", "-f text");
        let outcome = run_store(&text_line, &store);
        assert_eq!(outcome.code, EXIT_OK, "{text_line}: {}", outcome.stderr);
        // The svg document renders through the same dispatch; the
        // single-wheel return wheel needs more than the debug
        // test-thread stack, so it is also covered over the real
        // binary in
        // `call_smoke.rs::call_chart_data_trio_runs_over_the_binary`.
        if chart_type != "SingleReturnChart" {
            let svg_line = call_line.replace("-f json", "-f svg");
            let outcome = run_store(&svg_line, &store);
            assert_eq!(outcome.code, EXIT_OK, "{svg_line}: {}", outcome.stderr);
            assert!(
                outcome.stdout.contains("<svg"),
                "{svg_line}: {}",
                outcome.stdout
            );
        }
    }
    // The document refusals keep their exit roles: a missing return
    // document, a bad composite document, a missing `-s` on the return
    // entry and a `-s` on the composite entry (no subject slot there).
    let bad_doc = docs.join("bad.json");
    std::fs::write(&bad_doc, "[1, 2]").expect("bad doc is writable");
    let outcome = run_store(
        &format!(
            "call ChartDataFactory.create_composite_chart_data --param composite_subject={} -f json",
            bad_doc.display()
        ),
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(outcome.stdout.is_empty());
    assert!(outcome.stderr.starts_with("kerykeion: error:"));
    assert!(outcome.stderr.contains("object"));
    let outcome = run_store(
        "call ChartDataFactory.create_return_chart_data -s ada -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome.stderr.contains("ChartDataFactory.create_return_chart_data() missing 1 required positional argument: 'return_subject'"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call ChartDataFactory.create_return_chart_data -f json",
        &store,
    );
    let missing = "ChartDataFactory.create_return_chart_data() missing 2 required positional arguments: 'natal_subject' and 'return_subject'";
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(outcome.stderr.contains(missing), "{}", outcome.stderr);
    assert!(outcome.stdout.is_empty());
    let before_options = run_store(
        "--traceback call ChartDataFactory.create_return_chart_data --param axis_orb_limit=0 -f wat",
        &store,
    );
    assert_eq!(before_options.code, EXIT_INVALID_INPUT);
    assert_eq!(before_options.stderr, format!("TypeError: {missing}\n"));
    assert!(before_options.stdout.is_empty());
    for (method, parameter) in [
        ("create_composite_chart_data", "composite_subject"),
        ("create_single_wheel_return_chart_data", "return_subject"),
    ] {
        let outcome = run_store(
            &format!("--traceback call ChartDataFactory.{method} --param axis_orb_limit=0 -f wat"),
            &store,
        );
        assert_eq!(outcome.code, EXIT_INVALID_INPUT);
        assert_eq!(
            outcome.stderr,
            format!(
                "TypeError: ChartDataFactory.{method}() missing 1 required positional argument: '{parameter}'\n"
            )
        );
        assert!(outcome.stdout.is_empty());
    }
    let coercion = run_store(
        "call ChartDataFactory.create_return_chart_data --param axis_orb_limit=invalid -f json",
        &store,
    );
    assert_eq!(coercion.code, EXIT_INVALID_INPUT);
    assert!(
        coercion
            .stderr
            .contains("could not convert string to float")
    );
    assert!(!coercion.stderr.contains("required positional"));
    let profile = run_store(
        "call ChartDataFactory.create_return_chart_data -s missing-return-profile --param axis_orb_limit=0 -f json",
        &store,
    );
    assert_eq!(profile.code, EXIT_INVALID_INPUT);
    assert!(
        profile.stderr.contains("missing-return-profile"),
        "{}",
        profile.stderr
    );
    assert!(!profile.stderr.contains("required positional"));
    assert!(
        !profile
            .stderr
            .contains("axis-orb-limit must be a positive number")
    );
    let provided_profile = run_store(
        "call ChartDataFactory.create_return_chart_data -s ada --param axis_orb_limit=0 -f wat",
        &store,
    );
    assert_eq!(provided_profile.code, EXIT_INVALID_INPUT);
    assert!(provided_profile.stderr.contains("ChartDataFactory.create_return_chart_data() missing 1 required positional argument: 'return_subject'"), "{}", provided_profile.stderr);
    assert!(provided_profile.stdout.is_empty());
    let outcome = run_store(
        &format!(
            "call ChartDataFactory.create_composite_chart_data -s ada --param composite_subject={} -f json",
            composite_doc.display()
        ),
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome.stderr.contains("-s is not used here"),
        "{}",
        outcome.stderr
    );
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn call_report_row_failure_exits_without_payload_or_file() {
    let store = test_store();
    let document = store.join("malformed-receptions.json");
    let output = store.join("report.txt");
    let input = serde_json::json!({"receptions": [{
        "first_planet": "first\rsecond", "second_planet": "Moon", "reception_type": "domicile"
    }]});
    std::fs::write(&document, serde_json::to_vec(&input).unwrap()).unwrap();
    // The original reception is rejected by its declared ClassicalPlanet field.
    for method in ["generate_report", "print_report"] {
        let outcome = run_store(
            &format!(
                "call ReportGenerator.{method} --param model={} -f text -o {}",
                document.display(),
                output.display()
            ),
            &store,
        );
        assert_eq!(outcome.code, EXIT_INVALID_INPUT, "{}", outcome.stderr);
        assert!(outcome.stdout.is_empty());
        assert!(!output.exists());
    }
    let mut valid = input;
    valid["receptions"][0]["first_planet"] = serde_json::json!("Sun");
    std::fs::write(&document, serde_json::to_vec(&valid).unwrap()).unwrap();
    let outcome = run_store(
        &format!(
            "call ReportGenerator.generate_report --param model={} -f text",
            document.display()
        ),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "{}", outcome.stderr);
    assert!(outcome.stdout.contains("Sun"));

    // The valid free-text lord is in column two and renders successfully.
    // Retain that input as a positive control rather than assuming a row error.
    let firdaria_document = store.join("row-failure-firdaria.json");
    let firdaria = serde_json::json!({
        "is_diurnal": true,
        "periods": [{
            "lord": "first\rsecond", "years": 10, "age_start": 0, "age_end": 10,
            "start": "owned-start", "end": "owned-end"
        }]
    });
    let admitted: kerykeion_core::techniques::firdaria::Firdaria =
        serde_json::from_value(firdaria.clone()).expect("Source-valid free-text period");
    assert_eq!(admitted.periods[0].lord, "first\rsecond");
    std::fs::write(&firdaria_document, serde_json::to_vec(&firdaria).unwrap()).unwrap();
    for method in ["generate_report", "print_report"] {
        let outcome = run_store(
            &format!(
                "call ReportGenerator.{method} --param model={} -f text",
                firdaria_document.display()
            ),
            &store,
        );
        assert_eq!(outcome.code, EXIT_OK, "{}", outcome.stderr);
        assert!(outcome.stdout.contains("Firdaria"), "{}", outcome.stdout);
        assert!(!output.exists());
    }

    // Point names have a free string union member. The existing celestial
    // selection retains this point, and its name is the table's first column.
    let point_document = store.join("row-failure-subject.json");
    let mut subject: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../../validation/references/reference-report/subject_enriched.input.json"
    ))
    .expect("existing owned subject input");
    let mut point = subject["sun"].clone();
    point["name"] = serde_json::json!("first\rsecond");
    subject["sun"] = point;
    let admitted = kerykeion_core::subjects::subject::dated_subject_from_model_document(&subject)
        .expect("Source-valid free point name");
    assert_eq!(admitted.sun.as_ref().unwrap().name, "first\rsecond");
    std::fs::write(&point_document, serde_json::to_vec(&subject).unwrap()).unwrap();
    for method in ["generate_report", "print_report"] {
        let outcome = run_store(
            &format!(
                "call ReportGenerator.{method} --param model={} -f text -o {}",
                point_document.display(),
                output.display()
            ),
            &store,
        );
        assert_eq!(outcome.code, 1, "{}", outcome.stderr);
        assert!(
            outcome.stderr.contains("list index out of range"),
            "{}",
            outcome.stderr
        );
        assert!(outcome.stdout.is_empty());
        assert!(!output.exists());
    }
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn call_chart_acquisition_precedes_format_and_retains_print_stdout() {
    let store = test_store();
    // All twenty owners bind before their body/options and late format. A file
    // in place of the profile store makes accidental service acquisition visible.
    let blocked_store = store.join("binding-only.json");
    std::fs::write(&blocked_store, "{}").unwrap();
    let required = [
        (
            "ChartDataFactory.create_chart_data",
            "ChartDataFactory.create_chart_data() missing 2 required positional arguments: 'chart_type' and 'first_subject'",
        ),
        (
            "ChartDataFactory.create_natal_chart_data",
            "ChartDataFactory.create_natal_chart_data() missing 1 required positional argument: 'subject'",
        ),
        (
            "ChartDataFactory.create_synastry_chart_data",
            "ChartDataFactory.create_synastry_chart_data() missing 2 required positional arguments: 'first_subject' and 'second_subject'",
        ),
        (
            "ChartDataFactory.create_transit_chart_data",
            "ChartDataFactory.create_transit_chart_data() missing 2 required positional arguments: 'natal_subject' and 'transit_subject'",
        ),
        (
            "ChartDataFactory.create_progression_chart_data",
            "ChartDataFactory.create_progression_chart_data() missing 2 required positional arguments: 'natal_subject' and 'progressed_subject'",
        ),
        (
            "ChartDataFactory.create_composite_chart_data",
            "ChartDataFactory.create_composite_chart_data() missing 1 required positional argument: 'composite_subject'",
        ),
        (
            "ChartDataFactory.create_return_chart_data",
            "ChartDataFactory.create_return_chart_data() missing 2 required positional arguments: 'natal_subject' and 'return_subject'",
        ),
        (
            "ChartDataFactory.create_single_wheel_return_chart_data",
            "ChartDataFactory.create_single_wheel_return_chart_data() missing 1 required positional argument: 'return_subject'",
        ),
        (
            "ChartDrawer.generate_svg_string",
            "ChartDrawer.__init__() missing 1 required positional argument: 'chart_data'",
        ),
        (
            "ChartDrawer.generate_wheel_only_svg_string",
            "ChartDrawer.__init__() missing 1 required positional argument: 'chart_data'",
        ),
        (
            "ChartDrawer.generate_aspect_grid_only_svg_string",
            "ChartDrawer.__init__() missing 1 required positional argument: 'chart_data'",
        ),
        (
            "ChartDrawer.save_svg",
            "ChartDrawer.__init__() missing 1 required positional argument: 'chart_data'",
        ),
        (
            "ChartDrawer.save_wheel_only_svg_file",
            "ChartDrawer.__init__() missing 1 required positional argument: 'chart_data'",
        ),
        (
            "ChartDrawer.save_aspect_grid_only_svg_file",
            "ChartDrawer.__init__() missing 1 required positional argument: 'chart_data'",
        ),
        (
            "ChartDrawer.set_up_theme",
            "ChartDrawer.__init__() missing 1 required positional argument: 'chart_data'",
        ),
        (
            "ReportGenerator.generate_report",
            "ReportGenerator.__init__() missing 1 required positional argument: 'model'",
        ),
        (
            "ReportGenerator.print_report",
            "ReportGenerator.__init__() missing 1 required positional argument: 'model'",
        ),
        (
            "BaseDominantStrategy.compute",
            "BaseDominantStrategy.compute() missing 2 required positional arguments: 'subject' and 'config'",
        ),
        (
            "BaseDominantStrategy.build_model",
            "BaseDominantStrategy.build_model() missing 1 required keyword-only argument: 'categories'",
        ),
        (
            "MoonPhaseDetailsFactory.from_subject",
            "MoonPhaseDetailsFactory.from_subject() missing 1 required positional argument: 'subject'",
        ),
    ];
    assert_eq!(required.len(), 20);
    for (target, message) in required {
        let missing = run_store(&format!("--traceback call {target} -f wat"), &blocked_store);
        assert_eq!(
            missing.code, EXIT_INVALID_INPUT,
            "{target}: {}",
            missing.stderr
        );
        assert_eq!(
            missing.stderr,
            format!("TypeError: {message}\n"),
            "{target}"
        );
        assert!(missing.stdout.is_empty(), "{target}");
    }
    write_recipe(&store, "ada", &rome_recipe());
    for (target, second) in [
        ("create_synastry_chart_data", "second_subject"),
        ("create_transit_chart_data", "transit_subject"),
        ("create_progression_chart_data", "progressed_subject"),
    ] {
        let missing = run_store(
            &format!(
                "--traceback call ChartDataFactory.{target} -s ada --param axis_orb_limit=0 -f wat"
            ),
            &store,
        );
        assert_eq!(
            missing.code, EXIT_INVALID_INPUT,
            "{target}: {}",
            missing.stderr
        );
        assert_eq!(
            missing.stderr,
            format!(
                "TypeError: ChartDataFactory.{target}() missing 1 required positional argument: '{second}'\n"
            )
        );
        assert!(missing.stdout.is_empty());
        let profile = run_store(
            &format!(
                "call ChartDataFactory.{target} -S missing-second --param axis_orb_limit=0 -f wat"
            ),
            &store,
        );
        assert_eq!(
            profile.code, EXIT_INVALID_INPUT,
            "{target}: {}",
            profile.stderr
        );
        assert!(
            profile.stderr.contains("missing-second"),
            "{}",
            profile.stderr
        );
        assert!(!profile.stderr.contains("missing 1 required"));
        assert!(!profile.stderr.contains("missing 2 required"));
        assert!(profile.stdout.is_empty());
    }
    let coercion = run_store(
        "call ChartDataFactory.create_natal_chart_data --param axis_orb_limit=invalid -f wat",
        &blocked_store,
    );
    assert_eq!(coercion.code, EXIT_INVALID_INPUT);
    assert!(
        coercion
            .stderr
            .contains("could not convert string to float"),
        "{}",
        coercion.stderr
    );
    assert!(!coercion.stderr.contains("required positional"));
    assert!(coercion.stdout.is_empty());
    let missing = run_store("call ChartDrawer.generate_svg_string -f wat", &store);
    let missing_message =
        "ChartDrawer.__init__() missing 1 required positional argument: 'chart_data'";
    assert_eq!(missing.code, EXIT_INVALID_INPUT);
    assert!(
        missing.stderr.contains(missing_message),
        "{}",
        missing.stderr
    );
    assert!(missing.stdout.is_empty());
    assert!(!missing.stderr.contains("unknown format"));
    let traced = run_store(
        "--traceback call ChartDrawer.generate_svg_string -f wat",
        &store,
    );
    assert_eq!(traced.code, EXIT_INVALID_INPUT);
    assert_eq!(traced.stderr, format!("TypeError: {missing_message}\n"));
    assert!(traced.stdout.is_empty());
    let model = store.join("receptions.json");
    std::fs::write(&model, r#"{"receptions":[]}"#).unwrap();
    let base = format!("--param model={}", model.display());
    let generated = run_store(
        &format!("call ReportGenerator.generate_report {base} -f json"),
        &store,
    );
    assert_eq!(generated.code, EXIT_OK, "{}", generated.stderr);
    let report: String =
        serde_json::from_str(&generated.stdout).expect("actual returned report string");
    assert!(report.contains("Mutual Receptions"));
    for format in ["wat", "xml", "svg"] {
        let printed = run_store(
            &format!("call ReportGenerator.print_report {base} -f {format}"),
            &store,
        );
        assert_ne!(printed.code, EXIT_OK);
        assert_eq!(
            printed.stdout,
            format!("{report}\n"),
            "{format}: {}",
            printed.stderr
        );
    }
    let printed = run_store(
        &format!("call ReportGenerator.print_report {base} -f json"),
        &store,
    );
    assert_eq!(printed.code, EXIT_OK, "{}", printed.stderr);
    assert_eq!(printed.stdout, format!("{report}\nnull\n"));
    let printed = run_store(
        &format!("call ReportGenerator.print_report {base} -f text --envelope"),
        &store,
    );
    assert_eq!(printed.code, EXIT_INVALID_INPUT, "{}", printed.stderr);
    assert_eq!(printed.stdout, format!("{report}\n"));
    let printed = run_store(
        &format!(
            "call ReportGenerator.print_report {base} -f json -o {}",
            store.display()
        ),
        &store,
    );
    assert_ne!(printed.code, EXIT_OK);
    assert_eq!(printed.stdout, format!("{report}\n"));
    std::fs::remove_dir_all(store).unwrap();
}

#[test]
fn call_canonical_chart_json_omits_native_sidecars() {
    let store = test_store();
    let references = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../validation/references/reference-return-chartdata");
    let natal = references.join("natal_subject.json");
    let solar = references.join("solar_return_subject.json");
    let expected: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&solar).unwrap()).unwrap();
    let cases = [
        (
            "single",
            format!(
                "call ChartDataFactory.create_single_wheel_return_chart_data --param return_subject={} -f json",
                solar.display()
            ),
            "subject",
        ),
        (
            "dual",
            format!(
                "call ChartDataFactory.create_return_chart_data --param natal_subject={} --param return_subject={} -f json",
                natal.display(),
                solar.display()
            ),
            "second_subject",
        ),
    ];
    let mut leaked = Vec::new();
    for (label, command, slot) in cases {
        let outcome = run_store(&command, &store);
        assert_eq!(outcome.code, EXIT_OK, "{label}: {}", outcome.stderr);
        assert!(outcome.stderr.is_empty(), "{label}: {}", outcome.stderr);
        let payload: serde_json::Value = serde_json::from_str(&outcome.stdout).unwrap();
        // These admitted return documents have no USER epoch or catalog Sun
        // magnitude. Public Base/Point models still declare those null fields.
        for field in ["custom_ayanamsa_t0", "custom_ayanamsa_ayan_t0"] {
            assert_eq!(
                payload[slot].get(field),
                Some(&serde_json::Value::Null),
                "{label}: return public field {field}"
            );
        }
        assert_eq!(
            payload[slot]["sun"].get("magnitude"),
            Some(&serde_json::Value::Null),
            "{label}: return point public magnitude"
        );
        if label == "dual" {
            assert_eq!(
                payload["first_subject"]["sun"].get("magnitude"),
                Some(&serde_json::Value::Null),
                "dated parent point public magnitude"
            );
            assert_eq!(
                payload.get("relationship_score"),
                Some(&serde_json::Value::Null),
                "return comparison has no relationship score"
            );
        }
        assert_eq!(
            payload[slot]["return_type"], expected["return_type"],
            "{label}: actual Return class"
        );
        assert_eq!(
            payload[slot]["name"], expected["name"],
            "{label}: original subject"
        );
        assert!(
            payload[slot].get("year").is_none(),
            "{label}: no invented civil fields"
        );
        assert!(payload.get("aspects").unwrap().is_array());
        for name in [
            "single_return_type",
            "first_return_type",
            "second_return_type",
            "composite_info",
        ] {
            if payload.get(name).is_some() {
                leaked.push(format!("{label}.{name}"));
            }
        }
    }
    std::fs::remove_dir_all(store).unwrap();
    assert!(
        leaked.is_empty(),
        "canonical CLI output leaked native fields: {leaked:?}"
    );
}

#[test]
fn call_drawer_and_late_svg_keep_missing_metadata_exception_roles() {
    let store = test_store();
    let chart: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../../validation/references/reference-report/single_return.input.json"
    ))
    .unwrap();
    let path = store.join("chart.json");
    let returned = store.join("returned.json");
    for (field, class, message, code) in [
        (
            "lat",
            "TypeError",
            "'<' not supported between instances of 'NoneType' and 'float'",
            4,
        ),
        (
            "iso_formatted_local_datetime",
            "AttributeError",
            "'NoneType' object has no attribute 'startswith'",
            1,
        ),
    ] {
        let mut document = chart.clone();
        document["subject"][field] = serde_json::Value::Null;
        std::fs::write(&path, serde_json::to_vec(&document).unwrap()).unwrap();
        std::fs::write(&returned, serde_json::to_vec(&document["subject"]).unwrap()).unwrap();
        for command in [
            format!(
                "call ChartDrawer.generate_svg_string --param chart_data={} -f text",
                path.display()
            ),
            format!(
                "call ChartDataFactory.create_single_wheel_return_chart_data --param return_subject={} -f svg",
                returned.display()
            ),
        ] {
            for trace in [false, true] {
                let command = format!("{}{command}", if trace { "--traceback " } else { "" });
                let outcome = run_store(&command, &store);
                assert_eq!(outcome.code, code, "{field}: {}", outcome.stderr);
                assert!(outcome.stdout.is_empty(), "{field}: no payload after error");
                if trace || code == 1 {
                    assert!(
                        outcome.stderr.contains(&format!("{class}: {message}\n")),
                        "{field}: {}",
                        outcome.stderr
                    );
                } else {
                    assert_eq!(outcome.stderr, format!("kerykeion: error: {message}\n"));
                }
                assert_eq!(
                    outcome.stderr.contains("rerun with --traceback"),
                    code == 1 && !trace,
                    "{field}: {}",
                    outcome.stderr
                );
                assert!(!outcome.stderr.contains("InternalError"));
                assert!(!outcome.stderr.contains("InvalidConfiguration"));
            }
        }
    }
    std::fs::remove_dir_all(store).unwrap();
}

#[test]
fn call_chart_readers_ignore_native_sidecars_before_union_validation() {
    let store = test_store();
    let references = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../validation/references/reference-return-chartdata");
    let clean_path = store.join("clean-chart.json");
    let extra_path = store.join("extra-chart.json");
    let mut failures = Vec::new();
    for (label, filename) in [("single", "single_solar.json"), ("dual", "dual_solar.json")] {
        let clean: serde_json::Value =
            serde_json::from_slice(&std::fs::read(references.join(filename)).unwrap()).unwrap();
        let mut raw = clean.clone();
        raw["single_return_type"] = serde_json::json!([]);
        raw["first_return_type"] = serde_json::json!({"invalid":"native"});
        raw["second_return_type"] = serde_json::json!(false);
        raw["composite_info"] = serde_json::json!(42);
        std::fs::write(&clean_path, serde_json::to_vec(&clean).unwrap()).unwrap();
        std::fs::write(&extra_path, serde_json::to_vec(&raw).unwrap()).unwrap();
        for target in ["to_context", "ReportGenerator.generate_report"] {
            let clean_outcome = run_store(
                &format!(
                    "call {target} --param model={} -f json",
                    clean_path.display()
                ),
                &store,
            );
            assert_eq!(
                clean_outcome.code, EXIT_OK,
                "{label}/{target} clean setup: {}",
                clean_outcome.stderr
            );
            assert!(
                !clean_outcome.stdout.is_empty(),
                "{label}/{target}: actual canonical output"
            );
            let outcome = run_store(
                &format!(
                    "call {target} --param model={} -f json",
                    extra_path.display()
                ),
                &store,
            );
            if outcome.code != clean_outcome.code
                || outcome.stdout != clean_outcome.stdout
                || outcome.stderr != clean_outcome.stderr
            {
                failures.push(format!(
                    "{label}/{target}: code={}, same_output={}, same_error={}",
                    outcome.code,
                    outcome.stdout == clean_outcome.stdout,
                    outcome.stderr == clean_outcome.stderr
                ));
            }
        }
    }
    std::fs::remove_dir_all(store).unwrap();
    assert!(
        failures.is_empty(),
        "Source-ignored chart extras changed union selection: {failures:?}"
    );
}

#[test]
fn call_report_preserves_selected_astrological_subject_with_return_extra() {
    // The existing subject report needs a larger debug stack. The same CLI
    // service runs in process; no external binary or new model is constructed.
    std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(|| {
            let store = test_store();
            let file = store.join("nominal-subject.json");
            let subject: serde_json::Value = serde_json::from_str(include_str!(
                "../../../../../validation/references/reference-report/subject_enriched.input.json"
            ))
            .unwrap();
            assert!(subject.get("return_type").is_none());
            let mut extra = subject.clone();
            extra["return_type"] = serde_json::json!("Solar");
            let run = |document: &serde_json::Value| {
                std::fs::write(&file, document.to_string()).unwrap();
                run_store(
                    &format!(
                        "call ReportGenerator.generate_report --param model={} -f json",
                        file.display()
                    ),
                    &store,
                )
            };
            let baseline = run(&subject);
            let with_extra = run(&extra);
            std::fs::remove_dir_all(&store).unwrap();
            assert_eq!(baseline.code, EXIT_OK, "{}", baseline.stderr);
            assert!(baseline.stderr.is_empty());
            let report: String = serde_json::from_str(&baseline.stdout).unwrap();
            assert!(!report.is_empty());
            assert!(report.contains(subject["name"].as_str().unwrap()));
            assert_eq!(with_extra.code, EXIT_OK, "{}", with_extra.stderr);
            assert!(with_extra.stderr.is_empty());
            // The declared Astro model ignores this unknown extra. A later
            // report reader must not reclassify it as a planetary return.
            assert!(
                with_extra.stdout == baseline.stdout,
                "an ignored return_type extra must preserve the complete selected-subject report"
            );
        })
        .unwrap()
        .join()
        .unwrap();
}
