//! Exercise command dispatch with real command-line arguments and bounded inputs.

use super::*;

// Public model dumps retain disabled optional fields as explicit JSON nulls.
fn assert_subject_field_null(stdout: &str, field: &str) {
    let payload: serde_json::Value =
        serde_json::from_str(stdout).expect("stdout is a clean JSON payload");
    assert!(
        payload.get(field).is_some_and(serde_json::Value::is_null),
        "disabled subject field {field} must be present as null"
    );
}

pub(super) fn assert_point_field_null(stdout: &str, field: &str) {
    fn check(value: &serde_json::Value, field: &str) -> usize {
        match value {
            serde_json::Value::Object(object) if object.contains_key("point_type") => {
                assert!(
                    object.get(field).is_some_and(serde_json::Value::is_null),
                    "disabled point field {field} must be present as null"
                );
                1
            }
            serde_json::Value::Object(object) => {
                object.values().map(|value| check(value, field)).sum()
            }
            serde_json::Value::Array(values) => {
                values.iter().map(|value| check(value, field)).sum()
            }
            _ => 0,
        }
    }

    let payload: serde_json::Value =
        serde_json::from_str(stdout).expect("stdout is a clean JSON payload");
    assert!(
        check(&payload, field) > 0,
        "subject JSON must contain points"
    );
}

#[test]
fn unknown_command_is_usage_with_hint() {
    let outcome = run(&argv("nattal"), true);
    assert_eq!(outcome.code, EXIT_USAGE);
    assert!(outcome.stderr.contains("natal"));
    assert!(outcome.stdout.is_empty());
}

#[test]
fn natal_needs_time() {
    let outcome = run(
        &argv("natal --date 1990-07-15 --lat 41.9 --lng 12.5 --tz Europe/Rome"),
        true,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(outcome.stderr.contains("--time"));
}

#[test]
fn natal_rejects_partial_coordinates() {
    let outcome = run(
        &argv("natal --date 1990-07-15 --time 10:30 --lat 41.9"),
        true,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(outcome.stderr.contains("all-or-nothing"));
}

#[test]
fn natal_wires_calc_toggles_and_set() {
    // `--with`/`--without`/`--set` on the inline path: the
    // toggles flip the same enrichments the stored recipe carries, and
    // `--set` overrides the inline flags (profile → inline → with →
    // without → set, like the pinned `merge_inputs`).
    let base =
        "natal --date 1990-07-15 --time 10:30 --lat 41.9 --lng 12.5 --tz Europe/Rome -f json";
    let plain = run(&argv(base), true);
    assert_eq!(plain.code, EXIT_OK, "plain: {}", plain.stderr);
    assert_point_field_null(&plain.stdout, "decan_number");
    assert!(
        plain.stdout.contains("\"lunar_phase\": {"),
        "lunar phase on by default"
    );

    let dignities = run(&argv(&format!("{base} --with dignities")), true);
    assert_eq!(dignities.code, EXIT_OK, "--with: {}", dignities.stderr);
    assert!(
        dignities.stdout.contains("\"decan_number\":"),
        "dignities on: {}",
        &dignities.stdout[..dignities.stdout.len().min(400)]
    );

    let no_lunar = run(&argv(&format!("{base} --without lunar_phase")), true);
    assert_eq!(no_lunar.code, EXIT_OK, "--without: {}", no_lunar.stderr);
    assert_subject_field_null(&no_lunar.stdout, "lunar_phase");

    let nakshatra = run(&argv(&format!("{base} --with nakshatra")), true);
    assert_eq!(
        nakshatra.code, EXIT_OK,
        "--with nakshatra: {}",
        nakshatra.stderr
    );
    assert!(nakshatra.stdout.contains("\"nakshatra\":"), "nakshatra on");

    // `--set` overrides the inline flags, like the pin's merged recipe.
    let renamed = run(
        &argv(&format!("{base} --set name=Bob --set lat=42.5")),
        true,
    );
    assert_eq!(renamed.code, EXIT_OK, "--set: {}", renamed.stderr);
    assert!(
        renamed.stdout.contains("\"name\": \"Bob\""),
        "name overridden"
    );
    assert!(
        renamed.stdout.contains("\"lat\": 42.5"),
        "lat overridden: {}",
        &renamed.stdout[..renamed.stdout.len().min(400)]
    );

    // A `--set` round trip with identical values changes nothing.
    let round_trip = run(
        &argv(&format!(
            "{base} --set lat=41.9 --set name=Ada --set seconds=0"
        )),
        true,
    );
    assert_eq!(
        round_trip.code, EXIT_OK,
        "round trip: {}",
        round_trip.stderr
    );
}

#[test]
fn natal_set_beats_with_and_without() {
    // Pin order: `--with` first, `--without` second, `--set` last, so
    // `--set` wins over both and `--without` wins over `--with`.
    let base =
        "natal --date 1990-07-15 --time 10:30 --lat 41.9 --lng 12.5 --tz Europe/Rome -f json";
    let set_wins = run(
        &argv(&format!(
            "{base} --with dignities --set calculate_dignities=false"
        )),
        true,
    );
    assert_eq!(set_wins.code, EXIT_OK, "--set wins: {}", set_wins.stderr);
    assert_point_field_null(&set_wins.stdout, "decan_number");
    let without_wins = run(
        &argv(&format!("{base} --with lunar_phase --without lunar_phase")),
        true,
    );
    assert_eq!(
        without_wins.code, EXIT_OK,
        "--without wins: {}",
        without_wins.stderr
    );
    assert_subject_field_null(&without_wins.stdout, "lunar_phase");
    let set_reenables = run(
        &argv(&format!(
            "{base} --without lunar_phase --set calculate_lunar_phase=true"
        )),
        true,
    );
    assert_eq!(
        set_reenables.code, EXIT_OK,
        "--set re-enables: {}",
        set_reenables.stderr
    );
    assert!(
        set_reenables.stdout.contains("\"lunar_phase\": {"),
        "--set true re-enables"
    );
}

#[test]
fn natal_with_nutation_serves_block() {
    // Served since the ECL_NUT slice: `--with nutation` (or an enabling
    // `--set`) populates the four-word block; `--without` wins over
    // `--with` and the block is null by default.
    let base =
        "natal --date 1990-07-15 --time 10:30 --lat 41.9 --lng 12.5 --tz Europe/Rome -f json";
    let served = run(&argv(&format!("{base} --with nutation")), true);
    assert_eq!(served.code, EXIT_OK, "--with nutation: {}", served.stderr);
    for key in [
        "\"nutation\": {",
        "\"true_obliquity\"",
        "\"mean_obliquity\"",
        "\"nutation_longitude\"",
        "\"nutation_obliquity\"",
    ] {
        assert!(served.stdout.contains(key), "missing {key}");
    }
    let via_set = run(
        &argv(&format!("{base} --set calculate_nutation=true")),
        true,
    );
    assert_eq!(via_set.code, EXIT_OK, "--set: {}", via_set.stderr);
    assert!(
        via_set.stdout.contains("\"nutation\": {"),
        "--set true serves the block"
    );
    let without_wins = run(
        &argv(&format!("{base} --with nutation --without nutation")),
        true,
    );
    assert_eq!(
        without_wins.code, EXIT_OK,
        "--without wins: {}",
        without_wins.stderr
    );
    assert_subject_field_null(&without_wins.stdout, "nutation");
    let absent = run(&argv(base), true);
    assert_eq!(absent.code, EXIT_OK, "default: {}", absent.stderr);
    assert_subject_field_null(&absent.stdout, "nutation");
}

#[test]
fn natal_with_gauquelin_and_local_space_serves_like_pin() {
    // Served like `--with nutation` above: the flags thread through
    // `BirthData` into the local-space and Gauquelin enrichments (source
    // `ChartConfiguration.calculate_gauquelin/calculate_local_space`),
    // populating the 36-sector ring, per-point sectors and the
    // local-space horizon projection.
    //
    // Inputs mirror the owned pin+LEB fixture
    // `validation/references/reference-local-space-gauquelin/tropical_rome.json`
    // (Kerykeion 6.0.3 + libephemeris 3.2.1, provenance in that
    // directory); the serving engine here is the temporary Swiss
    // backend, so the assertions reuse the back04 predeclared budgets
    // (ring 0.05 deg, sectors 0.002 except the Moon at 0.25, horizon
    // 0.05 deg) instead of exact equality.
    let base =
        "natal --date 1990-06-16 --time 20:30 --lat 41.9028 --lng 12.4964 --tz Europe/Rome -f json";
    let outcome = run(
        &argv(&format!("{base} --with gauquelin --with local_space")),
        true,
    );
    assert_eq!(outcome.code, EXIT_OK, "with both: {}", outcome.stderr);
    let payload: serde_json::Value =
        serde_json::from_str(&outcome.stdout).expect("stdout is a clean JSON payload");
    let ring = payload
        .get("gauquelin_sector_cusps")
        .and_then(|ring| ring.as_array())
        .expect("36-sector ring present");
    assert_eq!(ring.len(), 36, "ring has 36 cusps");
    let cusp0 = ring[0].as_f64().expect("cusp 0 numeric");
    assert!(
        (cusp0 - 262.7377).abs() <= 0.05,
        "ring cusp 0 ~262.7377 (pin LEB), got {cusp0}"
    );
    let num = |point: &str, key: &str| -> f64 {
        payload
            .get(point)
            .and_then(|entry| entry.get(key))
            .and_then(|value| value.as_f64())
            .unwrap_or_else(|| panic!("{point}.{key} numeric"))
    };
    assert!(
        (num("sun", "gauquelin_sector") - 18.7634).abs() <= 0.002,
        "Sun sector ~18.7634: {}",
        payload.get("sun").expect("sun present")
    );
    assert!(
        (num("sun", "azimuth") - 120.2265).abs() <= 0.05,
        "Sun azimuth ~120.2265"
    );
    assert!(
        (num("sun", "altitude_above_horizon") - 1.8902).abs() <= 0.05,
        "Sun altitude ~1.8902"
    );
    assert!(
        (num("moon", "gauquelin_sector") - 29.4451).abs() <= 0.25,
        "Moon sector ~29.4451 (lunar engine delta)"
    );

    // The `--set` spelling rides the same recipe slots.
    let via_set = run(
        &argv(&format!(
            "{base} --set calculate_gauquelin=true --set calculate_local_space=true"
        )),
        true,
    );
    assert_eq!(via_set.code, EXIT_OK, "--set spelling: {}", via_set.stderr);
    let payload: serde_json::Value =
        serde_json::from_str(&via_set.stdout).expect("stdout is a clean JSON payload");
    let sector = payload
        .get("sun")
        .and_then(|sun| sun.get("gauquelin_sector"))
        .and_then(|value| value.as_f64())
        .expect("Sun sector numeric");
    assert!(
        (sector - 18.7634).abs() <= 0.002,
        "Sun sector via --set ~18.7634, got {sector}"
    );

    // `--without` wins over `--with`; disabled enrichment fields remain null.
    let without_wins = run(
        &argv(&format!(
            "{base} --with gauquelin --with local_space --without gauquelin --without local_space"
        )),
        true,
    );
    assert_eq!(
        without_wins.code, EXIT_OK,
        "--without wins: {}",
        without_wins.stderr
    );
    assert_point_field_null(&without_wins.stdout, "gauquelin_sector");
    assert_subject_field_null(&without_wins.stdout, "gauquelin_sector_cusps");
    assert_point_field_null(&without_wins.stdout, "azimuth");
    let absent = run(&argv(base), true);
    assert_eq!(absent.code, EXIT_OK, "default: {}", absent.stderr);
    assert_point_field_null(&absent.stdout, "gauquelin_sector");
    assert_subject_field_null(&absent.stdout, "gauquelin_sector_cusps");
    assert_point_field_null(&absent.stdout, "azimuth");
}

#[test]
fn natal_calc_toggle_errors() {
    // Every `--with`/`--without`/`--set` failure is invalid input
    // (exit 4): unknown features name the six short names verbatim like
    // the pin; `--set` keeps the `subject save` shape/whitelist/type errors.
    // Gauquelin/local space serve inline now (see
    // `natal_with_gauquelin_and_local_space_serves_like_pin`).
    let base = "natal --date 1990-07-15 --time 10:30 --lat 41.9 --lng 12.5 --tz Europe/Rome";
    for (tail, needle) in [
        ("--with teleportation", "unknown feature 'teleportation'"),
        ("--without levitation", "unknown feature 'levitation'"),
        ("--set lat42", "--set expects key=value"),
        ("--set _x=1", "refuses private parameter"),
        ("--set teleport=1", "is not a profile field"),
        ("--set lat=abc", "wrong type"),
        ("--set seconds=7.5", "wrong type"),
        ("--set city=Rome", "either --city or --lat"),
    ] {
        let outcome = run(&argv(&format!("{base} {tail}")), true);
        assert_eq!(outcome.code, EXIT_INVALID_INPUT, "tail {tail}");
        assert!(
            outcome.stderr.contains(needle),
            "tail {tail}: {}",
            outcome.stderr
        );
    }
    // `--set online=true` with complete coordinates performs no lookup
    // (explicit values are never overwritten, like the pin): the cast
    // succeeds offline.
    let outcome = run(&argv(&format!("{base} --set online=true -f json")), true);
    assert_eq!(
        outcome.code, EXIT_OK,
        "--set online=true: {}",
        outcome.stderr
    );
    assert!(
        outcome.stdout.contains("\"city\": \"Greenwich\""),
        "offline cast keeps the default city label"
    );
}

#[test]
fn now_applies_calc_and_set() {
    // `now` takes the same structured flags; the moment keys are
    // ignored (the current moment always wins, like the pin dropping
    // birth-only keys for the current-moment factory).
    let base = "now --lat 41.9 --lng 12.5 --tz Europe/Rome -f json";
    let no_lunar = run(&argv(&format!("{base} --without lunar_phase")), true);
    assert_eq!(no_lunar.code, EXIT_OK, "--without: {}", no_lunar.stderr);
    assert_subject_field_null(&no_lunar.stdout, "lunar_phase");
    let renamed = run(
        &argv(&format!("{base} --set name=NowBob --set date=2000-01-01")),
        true,
    );
    assert_eq!(renamed.code, EXIT_OK, "--set: {}", renamed.stderr);
    assert!(
        renamed.stdout.contains("\"name\": \"NowBob\""),
        "name overridden"
    );
    let served = run(
        &argv(&format!("{base} --with gauquelin --with local_space")),
        true,
    );
    assert_eq!(served.code, EXIT_OK, "--with gauquelin: {}", served.stderr);
    assert!(
        served.stdout.contains("\"gauquelin_sector\":"),
        "sectors on (live clock: presence only)"
    );
    assert!(
        served.stdout.contains("\"azimuth\":"),
        "horizon on (live clock: presence only)"
    );
}

#[test]
fn natal_wires_all_four_formats() {
    // svg/xml are real payloads now, not pending-slice errors.
    for format in ["text", "json", "xml", "svg"] {
        let line = format!(
            "natal --date 1990-07-15 --time 10:30 --lat 41.9 --lng 12.5 --tz Europe/Rome -f {format}"
        );
        let outcome = run(&argv(&line), true);
        assert_eq!(outcome.code, EXIT_OK, "format {format}: {}", outcome.stderr);
        assert!(
            !outcome.stdout.is_empty(),
            "format {format} emits a payload"
        );
    }
    let outcome = run(
        &argv("natal --date 1990-07-15 --time 10:30 --lat 41.9 --lng 12.5 --tz Europe/Rome -f svg"),
        true,
    );
    assert!(outcome.stdout.contains("<svg"));
    let outcome = run(
        &argv("natal --date 1990-07-15 --time 10:30 --lat 41.9 --lng 12.5 --tz Europe/Rome -f xml"),
        true,
    );
    assert!(outcome.stdout.trim_start().starts_with('<'));
    assert!(outcome.stdout.ends_with('\n'));
}

#[test]
fn now_rejects_moment_flags_as_usage() {
    let outcome = run(
        &argv("now --date 1990-07-15 --lat 41.9 --lng 12.5 --tz Europe/Rome"),
        true,
    );
    assert_eq!(outcome.code, EXIT_USAGE);
    assert!(
        outcome
            .stderr
            .contains("unrecognized arguments: --date 1990-07-15")
    );
    let outcome = run(
        &argv("now --time 10:30 --lat 41.9 --lng 12.5 --tz Europe/Rome"),
        true,
    );
    assert_eq!(outcome.code, EXIT_USAGE);
}

#[test]
fn now_help_names_no_moment_flags() {
    let outcome = run(&argv("now --help"), true);
    assert_eq!(outcome.code, EXIT_OK);
    assert!(outcome.stdout.contains("current moment"));
}

#[test]
fn transit_moment_pair_and_relocation_are_verbatim() {
    let store = test_store();
    write_pair(&store);
    let outcome = run_store("transit -s ada --to-date 2024-01-15", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome.stderr.contains(
            "--to-date and --to-time go together (omit both to transit the current moment)."
        ),
        "{}",
        outcome.stderr
    );
    let outcome = run_store("transit -s ada --lat 41.9", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
            outcome.stderr.contains(
                "a relocated transit needs --lat, --lng and --tz together (or none, to use the natal birthplace); \
                 the natal timezone does not match new coordinates."
            ),
            "{}",
            outcome.stderr
        );
    let outcome = run_store(
        "transit -s ada --city Rome --lat 41.9 --lng 12.5 --tz Europe/Rome",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome
            .stderr
            .contains("pass either --city or --lat/--lng/--tz, not both"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store("return -s ada --year 1991 --city Rome --offline", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
            outcome.stderr.contains(
                "--city cannot be resolved with --offline; drop it (geocoding needs the network) or pass \
                 --lat/--lng/--tz for an offline relocated return."
            ),
            "{}",
            outcome.stderr
        );
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn return_and_progression_seeds_are_required() {
    let store = test_store();
    write_pair(&store);
    let outcome = run_store("return -s ada", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome.stderr.contains("return needs --year"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store("return -s ada --year 1991 --type Mars", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome
            .stderr
            .contains("--type must be Solar or Lunar, got 'Mars'"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store("progression -s ada", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome.stderr.contains("progression needs --target-year"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store("return -s ada --year blurp", &store);
    assert_eq!(outcome.code, EXIT_USAGE);
    assert!(outcome.stderr.contains("--year"), "{}", outcome.stderr);
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn synastry_json_pairs_two_real_casts() {
    let store = test_store();
    write_pair(&store);
    let outcome = run_store("synastry -s ada -S bob -f json", &store);
    assert_eq!(outcome.code, EXIT_OK, "{}", outcome.stderr);
    let payload: serde_json::Value =
        serde_json::from_str(&outcome.stdout).expect("stdout is a clean JSON payload");
    assert_eq!(payload["chart_type"], "Synastry");
    assert_eq!(payload["first_subject"]["name"], "Ada");
    assert_eq!(payload["second_subject"]["name"], "Bob");
    // Mid-July Sun in Cancer (~112° absolute): a real cast, not a fixture.
    let sun = payload["first_subject"]["sun"]["abs_pos"]
        .as_f64()
        .expect("the Sun carries an absolute longitude");
    assert!((110.0..115.0).contains(&sun), "Sun abs_pos = {sun}");
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn transit_json_casts_the_named_moment_in_the_natal_frame() {
    let store = test_store();
    write_recipe(
        &store,
        "whole",
        &serde_json::json!({
            "name": "Ada",
            "date": "1990-07-15",
            "time": "10:30",
            "lat": 41.9,
            "lng": 12.5,
            "tz_str": "Europe/Rome",
            "houses_system_identifier": "W",
        }),
    );
    let outcome = run_store(
        "transit -s whole --to-date 2024-01-15 --to-time 12:00 -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "{}", outcome.stderr);
    let payload: serde_json::Value =
        serde_json::from_str(&outcome.stdout).expect("stdout is a clean JSON payload");
    assert_eq!(payload["chart_type"], "Transit");
    assert_eq!(payload["second_subject"]["name"], "Transit");
    assert!(
        payload["second_subject"]["iso_formatted_local_datetime"]
            .as_str()
            .unwrap_or_default()
            .starts_with("2024-01-15T12:00"),
        "{}",
        payload["second_subject"]["iso_formatted_local_datetime"]
    );
    // The natal `_FRAME` rides the transit moment: Whole Sign here.
    assert_eq!(payload["first_subject"]["houses_system_identifier"], "W");
    assert_eq!(payload["second_subject"]["houses_system_identifier"], "W");
    assert_eq!(
        payload["second_subject"]["zodiac_type"],
        payload["first_subject"]["zodiac_type"]
    );
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn composite_return_and_progression_json_carry_real_moments() {
    let store = test_store();
    write_pair(&store);
    let outcome = run_store("composite -s ada -S bob -f json", &store);
    assert_eq!(outcome.code, EXIT_OK, "{}", outcome.stderr);
    let payload: serde_json::Value =
        serde_json::from_str(&outcome.stdout).expect("composite JSON parses");
    assert_eq!(payload["chart_type"], "Composite");
    assert!(
        payload["subject"]["name"]
            .as_str()
            .unwrap_or_default()
            .contains("Composite"),
        "{}",
        payload["subject"]["name"]
    );
    let outcome = run_store("return -s ada --year 1991 -f json", &store);
    assert_eq!(outcome.code, EXIT_OK, "{}", outcome.stderr);
    let payload: serde_json::Value =
        serde_json::from_str(&outcome.stdout).expect("return JSON parses");
    assert_eq!(payload["chart_type"], "DualReturnChart");
    // The first solar return after January 1991 for a mid-July birthday.
    assert!(
        payload["second_subject"]["iso_formatted_local_datetime"]
            .as_str()
            .unwrap_or_default()
            .starts_with("1991-07"),
        "{}",
        payload["second_subject"]["iso_formatted_local_datetime"]
    );
    let outcome = run_store(
        "return -s ada --year 1991 --month 8 --day 1 --type Lunar -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "{}", outcome.stderr);
    let payload: serde_json::Value =
        serde_json::from_str(&outcome.stdout).expect("lunar return JSON parses");
    assert_eq!(payload["chart_type"], "DualReturnChart");
    let outcome = run_store("progression -s ada --target-year 2020 -f json", &store);
    assert_eq!(outcome.code, EXIT_OK, "{}", outcome.stderr);
    let payload: serde_json::Value =
        serde_json::from_str(&outcome.stdout).expect("progression JSON parses");
    assert_eq!(payload["chart_type"], "Progression");
    assert_eq!(payload["first_subject"]["name"], "Ada");
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn natal_iso_utc_casts_through_the_wall_clock() {
    // 20:17 UTC is 15:17 in Chicago (CDT): the ISO arm lands on the same
    // wall clock — and the same Sun — as the equivalent --date/--time.
    let store = test_store();
    let outcome = run_store(
        "natal --iso-utc 1969-07-20T20:17:00Z --lat 29.55 --lng -95.0969 --tz America/Chicago -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "stderr: {}", outcome.stderr);
    let iso: serde_json::Value =
        serde_json::from_str(&outcome.stdout).expect("iso payload is JSON");
    let online = run_store(
        "natal --iso-utc 1969-07-20T20:17:00Z --lat 29.55 --lng -95.0969 --tz America/Chicago --online -f json",
        &store,
    );
    assert_eq!(online.code, EXIT_OK, "complete online: {}", online.stderr);
    assert_eq!(online.stdout, outcome.stdout);
    assert_eq!(iso["hour"], 15);
    assert_eq!(iso["minute"], 17);
    let outcome = run_store(
        "natal --date 1969-07-20 --time 15:17 --lat 29.55 --lng -95.0969 --tz America/Chicago -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "stderr: {}", outcome.stderr);
    let wall: serde_json::Value =
        serde_json::from_str(&outcome.stdout).expect("wall payload is JSON");
    assert_eq!(iso["sun"]["abs_pos"], wall["sun"]["abs_pos"]);
    // `--seconds` has no spelling on the ISO factory and is ignored.
    let outcome = run_store(
        "natal --iso-utc 1969-07-20T20:17:00Z --seconds 30 --lat 29.55 --lng -95.0969 --tz America/Chicago -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "stderr: {}", outcome.stderr);
    let ignored: serde_json::Value =
        serde_json::from_str(&outcome.stdout).expect("iso+seconds payload is JSON");
    assert_eq!(ignored["sun"]["abs_pos"], wall["sun"]["abs_pos"]);
    // A stored ISO-UTC recipe casts through the same arm.
    write_recipe(
        &store,
        "evt",
        &serde_json::json!({
            "name": "Evt",
            "iso_utc_time": "1969-07-20T20:17:00Z",
            "mode": "iso_utc",
            "lat": 29.55, "lng": -95.0969, "tz_str": "America/Chicago",
        }),
    );
    let outcome = run_store("natal -s evt -f json", &store);
    assert_eq!(outcome.code, EXIT_OK, "stderr: {}", outcome.stderr);
    let stored: serde_json::Value =
        serde_json::from_str(&outcome.stdout).expect("stored iso payload is JSON");
    assert_eq!(stored["sun"]["abs_pos"], wall["sun"]["abs_pos"]);
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn natal_iso_utc_grammar() {
    let store = test_store();
    let outcome = run_store(
        "natal --iso-utc not-a-date --lat 29.55 --lng -95.0969 --tz America/Chicago -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_KERYKEION);
    assert!(outcome.stderr.contains("Invalid ISO UTC timestamp"));
    // The pinned `now` takes no moment flags at all.
    let outcome = run_store(
        "now --iso-utc 1969-07-20T20:17:00Z --lat 29.55 --lng -95.0969 --tz America/Chicago -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_USAGE);
    assert!(
        outcome
            .stderr
            .contains("unrecognized arguments: --iso-utc 1969-07-20T20:17:00Z")
    );
    // A bare `iso_utc` mode without a moment names the missing flag.
    write_recipe(
        &store,
        "bare",
        &serde_json::json!({
            "name": "B", "mode": "iso_utc",
            "lat": 41.9, "lng": 12.5, "tz_str": "Europe/Rome",
        }),
    );
    let outcome = run_store("natal -s bare -f json", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(outcome.stderr.contains("iso_utc mode needs --iso-utc"));
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn aspects_runs_single_and_dual() {
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    write_recipe(&store, "bob", &rome_recipe());
    let outcome = run_store("aspects -s ada", &store);
    assert_eq!(outcome.code, EXIT_OK, "stderr: {}", outcome.stderr);
    assert!(!outcome.stdout.is_empty());
    assert!(outcome.stderr.is_empty());
    let outcome = run_store("aspects -s ada -f json", &store);
    assert_eq!(outcome.code, EXIT_OK, "stderr: {}", outcome.stderr);
    let payload: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    assert!(payload.get("aspects").is_some());
    assert!(payload.get("subject").is_some());
    let outcome = run_store("aspects -s ada -S bob -f json", &store);
    assert_eq!(outcome.code, EXIT_OK, "stderr: {}", outcome.stderr);
    let payload: serde_json::Value =
        serde_json::from_str(&outcome.stdout).expect("dual json payload");
    assert!(payload.get("first_subject").is_some());
    assert!(payload.get("second_subject").is_some());
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn aspects_empty_second_profile_uses_shared_source_admission() {
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    let owned = store.clone();
    let outcomes = std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(move || {
            let command = |extra: &[&str]| {
                let mut args = vec![
                    "aspects".to_owned(),
                    "-s".to_owned(),
                    "ada".to_owned(),
                    "-S".to_owned(),
                    String::new(),
                ];
                args.extend(extra.iter().map(|word| (*word).to_owned()));
                run_impl(&args, false, Some(&owned))
            };
            [
                command(&["--orb", "1"]),
                command(&["--declinations", "--aspects", "bogus"]),
                command(&["-f", "json"]),
            ]
        })
        .expect("aspects control thread")
        .join()
        .expect("aspects control returns");
    // Immutable Source's second resolver is guarded by truth, not Some/None.
    // Both exclusions happen after first subject/split/given and before engines.
    assert_eq!(outcomes[0].code, EXIT_INVALID_INPUT);
    assert!(
        outcomes[0]
            .stderr
            .contains(crate::call::cli_analysis::ECLIPTIC_ORB_ERROR),
        "{}",
        outcomes[0].stderr
    );
    assert_eq!(outcomes[1].code, EXIT_INVALID_INPUT);
    assert!(
        outcomes[1]
            .stderr
            .contains("--aspects does not apply to declination aspects"),
        "{}",
        outcomes[1].stderr
    );
    assert_eq!(outcomes[2].code, EXIT_OK, "{}", outcomes[2].stderr);
    let model: serde_json::Value =
        serde_json::from_str(&outcomes[2].stdout).expect("single JSON model");
    assert!(model.get("subject").is_some());
    assert!(model.get("first_subject").is_none());
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn aspects_declination_rules_and_blocks() {
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    let outcome = run_store("aspects -s ada --declinations --aspects trine", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome
            .stderr
            .contains("does not apply to declination aspects"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store("aspects -s ada --declinations --axis-orb-limit 2", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome.stderr.contains("--axis-orb-limit"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store("aspects -s ada --orb 1.5", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome.stderr.contains("--orb applies to --declinations"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store("aspects -s ada --declinations", &store);
    assert_eq!(outcome.code, EXIT_OK, "stderr: {}", outcome.stderr);
    assert!(
        outcome.stdout.contains("# AspectModel"),
        "{}",
        outcome.stdout
    );
    let outcome = run_store("aspects -s ada --declinations -f json", &store);
    assert_eq!(outcome.code, EXIT_OK, "stderr: {}", outcome.stderr);
    let payload: serde_json::Value =
        serde_json::from_str(&outcome.stdout).expect("declination json");
    assert!(payload.is_array());
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn aspects_ecliptic_table_and_axis_rule() {
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    let outcome = run_store(
        "aspects -s ada --aspects trine:6 --axis-orb-limit 2",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "stderr: {}", outcome.stderr);
    let outcome = run_store("aspects -s ada --axis-orb-limit 0", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome
            .stderr
            .contains("--axis-orb-limit must be a positive number"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store("aspects -s ada --aspects bogus", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome.stderr.contains("unknown aspect"),
        "{}",
        outcome.stderr
    );
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn dominants_runs_and_validates_flags() {
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    let outcome = run_store("dominants -s ada", &store);
    assert_eq!(outcome.code, EXIT_OK, "stderr: {}", outcome.stderr);
    assert!(!outcome.stdout.is_empty());
    let outcome = run_store("dominants -s ada --method elemental -f json", &store);
    assert_eq!(outcome.code, EXIT_OK, "stderr: {}", outcome.stderr);
    let outcome = run_store("dominants -s ada --method bogus", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome.stderr.contains("--method must be one of"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store("dominants -s ada --custom-weights not-json", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome
            .stderr
            .contains("--custom-weights is not valid JSON"),
        "{}",
        outcome.stderr
    );
    // No quoting in the test argv splitter: keep the JSON spaceless.
    let outcome = run_store(
        "dominants -s ada --custom-weights {\"Sun\":\"heavy\"}",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome.stderr.contains("custom_weights"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "dominants -s ada --custom-weights {\"Sun\":1.5} --score-breakdown",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "stderr: {}", outcome.stderr);
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn dominants_distinguishes_invalid_json_from_non_object_values() {
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    let object = run_store("dominants -s ada --custom-weights [1]", &store);
    assert_eq!(object.code, EXIT_INVALID_INPUT);
    assert!(
        object
            .stderr
            .contains(crate::call::cli_analysis::WEIGHTS_OBJECT_ERROR)
    );
    let invalid = run_store("dominants -s ada --custom-weights NaN", &store);
    assert_eq!(invalid.code, EXIT_INVALID_INPUT);
    assert!(
        invalid
            .stderr
            .contains("--custom-weights is not valid JSON")
    );
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn analysis_svg_and_xml_refusals_keep_their_roles() {
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    let outcome = run_store("aspects -s ada -f svg", &store);
    assert_eq!(outcome.code, EXIT_KERYKEION);
    assert!(
        outcome
            .stderr
            .contains("SVG output needs a chart-data model"),
        "{}",
        outcome.stderr
    );
    assert!(outcome.stdout.is_empty());
    let outcome = run_store("dominants -s ada -f xml", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome
            .stderr
            .contains("Unsupported model type: DominantsModel"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store("relationship-score -s ada -S ada -f xml", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome
            .stderr
            .contains("Unsupported model type: RelationshipScoreModel"),
        "{}",
        outcome.stderr
    );
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn analysis_envelope_wraps_json() {
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    let outcome = run_store("moon -s ada -f json --envelope", &store);
    assert_eq!(outcome.code, EXIT_OK, "stderr: {}", outcome.stderr);
    let payload: serde_json::Value =
        serde_json::from_str(&outcome.stdout).expect("envelope is JSON");
    assert!(payload.get("kerykeion").is_some());
    assert!(payload.get("warnings").is_some());
    assert!(payload.get("data").is_some());
    let outcome = run_store("moon -s ada -f text --envelope", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(outcome.stderr.contains("--envelope wraps the payload"));
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn analysis_helps_and_unknown_options() {
    let store = test_store();
    for command in ["aspects", "dominants", "moon", "relationship-score"] {
        let outcome = run_store(&format!("{command} --help"), &store);
        assert_eq!(outcome.code, EXIT_OK, "command {command}");
        assert!(outcome.stdout.contains("-s"), "command {command}");
    }
    let outcome = run_store("aspects -s ada --bogus", &store);
    assert_eq!(outcome.code, EXIT_USAGE);
    assert!(outcome.stderr.contains("unrecognized arguments: --bogus"));
    let outcome = run_store("moon -s ada --aspects trine", &store);
    assert_eq!(
        outcome.code, EXIT_USAGE,
        "undeclared analysis flags are usage errors"
    );
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn info_group_help_and_unknown_leaf() {
    let outcome = run(&argv("info"), true);
    assert_eq!(outcome.code, EXIT_OK);
    assert!(outcome.stdout.contains("literals"));
    let outcome = run(&argv("info literals"), true);
    assert_eq!(outcome.code, EXIT_OK, "stderr: {}", outcome.stderr);
    assert!(outcome.stdout.starts_with("{\n  \"ApsisKind\": ["));
    assert!(outcome.stderr.is_empty());
    let outcome = run(&argv("info literal"), true);
    assert_eq!(outcome.code, EXIT_USAGE);
    assert!(
        outcome
            .stderr
            .contains("argument <command>: invalid choice:")
    );
}

#[test]
fn transits_flag_exclusions_refuse() {
    let outcome = run(
        &argv("transits -s ada --from 2024-01-01 --to 2024-01-03 --refine"),
        true,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(outcome.stderr.contains("--refine sharpens exact moments"));
    let outcome = run(
        &argv("transits -s ada --from 2024-01-01 --to 2024-01-03 --events --include-subjects"),
        true,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(outcome.stderr.contains("cannot be combined with --events"));
    let outcome = run(
        &argv("transits -s ada --from 2024-01-01 --to 2024-01-03 --calculate-dignities"),
        true,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome
            .stderr
            .contains("--calculate-dignities on transits requires --include-subjects")
    );
}

#[test]
fn chart_drawer_accepts_flattened_python_composites_without_recalculation() {
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(|| {
            for fixture in [
                include_str!(
                    "../../../../validation/references/reference-composite-chartdata/midpoint_chartdata.json"
                ),
                include_str!(
                    "../../../../validation/references/reference-composite-chartdata/davison_chartdata.json"
                ),
            ] {
                let document: serde_json::Value = serde_json::from_str(fixture).unwrap();
                let data =
                    call_chart_data_document("ChartDrawer.generate_svg_string", &document).unwrap();
                let ChartData::CanonicalSingle(single) = &data else {
                    panic!("single composite");
                };
                let kerykeion_core::subjects::chart_data::ChartSubjectRef::Composite(subject) = single.subject.as_ref() else {
                    panic!("canonical composite subject");
                };
                assert_eq!(
                    serde_json::to_value(&single.aspects).unwrap(),
                    document["aspects"]
                );
                assert_eq!(
                    subject.sun.as_ref().unwrap().abs_pos,
                    document["subject"]["sun"]["abs_pos"].as_f64().unwrap()
                );
                assert_eq!(
                    subject.first_house.abs_pos,
                    document["subject"]["first_house"]["abs_pos"]
                        .as_f64()
                        .unwrap()
                );
                assert_eq!(subject.first_subject.name, document["subject"]["first_subject"]["name"].as_str().unwrap());
                assert_eq!(subject.second_subject.name, document["subject"]["second_subject"]["name"].as_str().unwrap());
                for style in [ChartStyle::Classic, ChartStyle::Modern] {
                    let drawer = ChartDrawer::with_options(
                        &data,
                        ChartDrawerOptions {
                            style,
                            ..Default::default()
                        },
                    )
                    .unwrap();
                    assert!(drawer.render().unwrap().svg.contains("<svg"));
                }
            }
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn flattened_composite_dynamic_channels_belong_to_the_composite() {
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(|| {
            let mut document: serde_json::Value = serde_json::from_str(include_str!(
                "../../../../validation/references/reference-composite-chartdata/midpoint_chartdata.json"
            ))
            .unwrap();
            let mut parent_midpoint = document["subject"]["first_subject"]["sun"].clone();
            parent_midpoint["name"] = serde_json::json!("Parent_Midpoint");
            parent_midpoint["point_type"] = serde_json::json!("Midpoint");
            document["subject"]["first_subject"]["active_midpoints"] =
                serde_json::json!([parent_midpoint]);
            let data =
                call_chart_data_document("ChartDrawer.generate_svg_string", &document).unwrap();
            let ChartData::CanonicalSingle(single) = data else {
                panic!("single composite");
            };
            let kerykeion_core::subjects::chart_data::ChartSubjectRef::Composite(subject) = single.subject.as_ref() else {
                panic!("canonical composite subject");
            };
            assert!(subject.active_midpoints.is_empty());

            let mut midpoint = document["subject"]["sun"].clone();
            midpoint["name"] = serde_json::json!("Sun_Moon_Midpoint");
            midpoint["point_type"] = serde_json::json!("Midpoint");
            let mut star = document["subject"]["moon"].clone();
            star["name"] = serde_json::json!("Composite Star");
            document["subject"]["active_midpoints"] = serde_json::json!([midpoint.clone()]);
            document["subject"]["fixed_stars"] = serde_json::json!([star.clone()]);
            let data =
                call_chart_data_document("ChartDrawer.generate_svg_string", &document).unwrap();
            let ChartData::CanonicalSingle(single) = data else {
                panic!("single composite");
            };
            let kerykeion_core::subjects::chart_data::ChartSubjectRef::Composite(subject) = single.subject.as_ref() else {
                panic!("canonical composite subject");
            };
            assert_eq!(subject.active_midpoints[0].name, "Sun_Moon_Midpoint");
            assert_eq!(subject.fixed_stars[0].name, "Composite Star");
            assert_eq!(
                serde_json::to_value(&subject.active_midpoints[0]).unwrap()["abs_pos"],
                midpoint["abs_pos"]
            );
            assert_eq!(
                serde_json::to_value(&subject.fixed_stars[0]).unwrap()["abs_pos"],
                star["abs_pos"]
            );
            document["subject"]["active_midpoints"] = serde_json::Value::Null;
            assert!(
                call_chart_data_document("ChartDrawer.generate_svg_string", &document).is_err()
            );
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn moon_and_relationship_use_shared_stage_owners() {
    let store = test_store();
    write_pair(&store);
    let moon = run_store("moon -s ada --location-precision 2 -f json", &store);
    assert_eq!(moon.code, EXIT_OK, "{}", moon.stderr);
    let value: serde_json::Value = serde_json::from_str(&moon.stdout).unwrap();
    assert_eq!(value["location"]["precision"], 2);
    let relationship = run_store(
        "relationship-score -s ada -S bob --score-version v1 --all-aspects -f json",
        &store,
    );
    assert_eq!(relationship.code, EXIT_OK, "{}", relationship.stderr);
    let value: serde_json::Value = serde_json::from_str(&relationship.stdout).unwrap();
    assert!(value.get("score_value").is_some());
    assert_eq!(value["subjects"].as_array().unwrap().len(), 2);
    let missing = run_store("relationship-score -s ada", &store);
    assert_eq!(missing.code, EXIT_INVALID_INPUT);
    assert!(
        missing
            .stderr
            .contains("relationship-score needs -S <profile>")
    );
    // Location precision is plain integer metadata, not a coordinate-rounding
    // domain. The same i64 value reaches both public command routes unchanged.
    let baseline: serde_json::Value = serde_json::from_str(&moon.stdout).unwrap();
    for precision in [2_147_483_648_i64, -2_147_483_649_i64] {
        for command in [
            format!("moon -s ada --location-precision {precision} -f json"),
            format!(
                "call MoonPhaseDetailsFactory.from_subject -s ada --param location_precision={precision} -f json"
            ),
        ] {
            let outcome = run_store(&command, &store);
            assert_eq!(
                outcome.code, EXIT_OK,
                "precision {precision}: {}",
                outcome.stderr
            );
            let value: serde_json::Value = serde_json::from_str(&outcome.stdout).unwrap();
            assert_eq!(value["location"]["precision"], serde_json::json!(precision));
            let mut expected = baseline.clone();
            expected["location"]["precision"] = serde_json::json!(precision);
            assert!(
                value == expected,
                "precision metadata changed an unrelated overview field"
            );
        }
    }
    // Ordinary options reject capacity at argv admission; call parameters
    // retain their existing application-input error classification.
    for (command, code) in [
        (
            "moon -s ada --location-precision 9223372036854775808",
            EXIT_USAGE,
        ),
        (
            "call MoonPhaseDetailsFactory.from_subject -s ada --param location_precision=9223372036854775808",
            EXIT_INVALID_INPUT,
        ),
    ] {
        let capacity = run_store(command, &store);
        assert_eq!(capacity.code, code);
        assert!(capacity.stderr.contains("native i64 capacity"));
    }
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn natal_inline_iso_online_forwards_host_diagnostics_before_frame_and_backend() {
    use std::{
        ffi::OsString,
        sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        },
    };
    struct Inputs(PathBuf);
    impl Drop for Inputs {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    struct Environment {
        path: OsString,
        path_reads: Arc<AtomicUsize>,
        engine_reads: Arc<AtomicUsize>,
        backend_setup_reads: Arc<AtomicUsize>,
    }
    impl crate::invocation_services::CommandEnvironment for Environment {
        fn var_os(&self, name: &str) -> Option<OsString> {
            match name {
                "PYTHONTZPATH" => {
                    self.path_reads.fetch_add(1, Ordering::Relaxed);
                    Some(self.path.clone())
                }
                "KERYKEION_BACKEND" => {
                    self.engine_reads.fetch_add(1, Ordering::Relaxed);
                    Some("libephemeris".into())
                }
                kerykeion_core::backend::libephemeris::LEB_MODE_ENV
                | kerykeion_core::backend::libephemeris::LEB_PATH_ENV => {
                    self.backend_setup_reads.fetch_add(1, Ordering::Relaxed);
                    None
                }
                _ => None,
            }
        }
    }
    struct UnreadClock;
    impl crate::invocation_services::CommandClock for UnreadClock {
        fn now_utc(&self) -> chrono::DateTime<chrono::Utc> {
            panic!("ISO preparation/frame refusal must not sample a clock")
        }
    }
    let inputs = Inputs(test_store());
    std::fs::create_dir_all(inputs.0.join("Scope")).unwrap();
    std::fs::copy("/usr/share/zoneinfo/Etc/GMT-2", inputs.0.join("Scope/Zone")).unwrap();
    let warning = "kerykeion: warning: Ignoring relative PYTHONTZPATH entry: relative\n";
    for (path, raw, frame, expected_paths, expected_warning, selected) in [
        (
            OsString::from("relative"),
            "2023-06-15T23:30:17Z",
            "",
            1,
            true,
            false,
        ),
        (OsString::new(), "2023-06-15T23:30:17Z", "", 1, false, false),
        (
            std::env::join_paths([Path::new("relative"), inputs.0.as_path()]).unwrap(),
            "2023-06-15T23:30:17Z",
            "--zodiac wat",
            1,
            true,
            true,
        ),
        (
            OsString::from("relative"),
            "not-an-instant",
            "--zodiac wat",
            0,
            false,
            false,
        ),
    ] {
        let path_reads = Arc::new(AtomicUsize::new(0));
        let engine_reads = Arc::new(AtomicUsize::new(0));
        let backend_setup_reads = Arc::new(AtomicUsize::new(0));
        let services = Arc::new(crate::invocation_services::CommandServices {
            environment: Some(Arc::new(Environment {
                path,
                path_reads: path_reads.clone(),
                engine_reads: engine_reads.clone(),
                backend_setup_reads: backend_setup_reads.clone(),
            })),
            clock: Some(Arc::new(UnreadClock)),
            ..Default::default()
        });
        let outcome = crate::run_command_with_services(
            &argv(&format!(
                "natal --iso-utc {raw} --lat 41.9 --lng 12.5 --tz Scope/Zone --online {frame} -f json"
            )),
            true,
            services,
        );
        let expected_code = if !selected {
            EXIT_KERYKEION
        } else {
            EXIT_INVALID_INPUT
        };
        assert_eq!(outcome.code, expected_code, "{}", outcome.stderr);
        assert!(outcome.stdout.is_empty());
        assert_eq!(path_reads.load(Ordering::Relaxed), expected_paths);
        // LibEphemeris selection is read before vendor configuration and again
        // at the engine gate afterward. Neither read constructs a native owner.
        assert_eq!(
            engine_reads.load(Ordering::Relaxed),
            2,
            "root selection and the post-configuration engine gate"
        );
        assert_eq!(
            backend_setup_reads.load(Ordering::Relaxed),
            0,
            "ISO/frame guards must precede native backend setup"
        );
        assert_eq!(outcome.stderr.starts_with(warning), expected_warning);
        assert_eq!(
            outcome.stderr.matches(warning.trim_end()).count(),
            usize::from(expected_warning)
        );
        if expected_paths == 0 {
            assert!(outcome.stderr.contains("Invalid ISO UTC timestamp"));
        } else if selected {
            assert!(outcome.stderr.contains("zodiac") && outcome.stderr.contains("wat"));
            assert!(!outcome.stderr.contains("Unknown timezone"));
        } else {
            assert!(outcome.stderr.contains("Unknown timezone: 'Scope/Zone'"));
        }
    }
}

/// Source birth recipes accept a five-digit year lexically, then the complete
/// factory CE constructor rejects it before timezone/backend work. These real
/// command inputs cover online/offline with every location field, so no GeoNames
/// call is needed. The missing owned zone prevents astronomy even on regression.
fn check_online_complete_birth_year_domain(stored: bool) {
    use std::{ffi::OsString, sync::Arc};
    struct Files(PathBuf);
    impl Drop for Files {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    struct Environment(PathBuf);
    impl crate::invocation_services::CommandEnvironment for Environment {
        fn var_os(&self, name: &str) -> Option<OsString> {
            match name {
                "PYTHONTZPATH" | "KERYKEION_EPHE_PATH" => Some(self.0.clone().into_os_string()),
                "KERYKEION_BACKEND" => Some("libephemeris".into()),
                _ => None,
            }
        }
    }
    struct NoClock;
    impl crate::invocation_services::CommandClock for NoClock {
        fn now_utc(&self) -> chrono::DateTime<chrono::Utc> {
            panic!("complete Source birth data does not resolve current defaults")
        }
    }
    let files = Files(test_store());
    let key = "Scope/YearLimit";
    let services = Arc::new(crate::invocation_services::CommandServices {
        environment: Some(Arc::new(Environment(files.0.clone()))),
        clock: Some(Arc::new(NoClock)),
        ..Default::default()
    });
    let invoke = |online: bool, date: &str, time: &str, globals: &str| {
        let line = if stored {
            write_recipe(
                &files.0,
                "online-year",
                &serde_json::json!({
                    "name": "Year domain", "mode": "birth", "date": date, "time": time,
                    "online": online, "lat": 41.9, "lng": 12.5, "tz_str": key,
                }),
            );
            format!("{globals} natal -s online-year -f json")
        } else {
            let mode = if online { "--online" } else { "--offline" };
            format!(
                "{globals} natal --date {date} --time {time} {mode} --lat 41.9 --lng 12.5 --tz {key} -f json"
            )
        };
        crate::invocation_services::with_services(services.clone(), || {
            run_impl(&argv(&line), true, Some(&files.0))
        })
    };
    for online in [true, false] {
        for year in [10000, 50000] {
            let date = format!("{year}-01-01");
            assert_eq!(
                crate::call::cli_validation::parse_date(&date).unwrap(),
                (year, 1, 1)
            );
            // Reuse the native timing constructors' admitted Source314 profile;
            // the standalone CLI does not select a harness-interpreter version.
            let detail = format!("year must be in 1..9999, not {year}");
            let message = format!(
                "Invalid birth date/time component: {detail}. Check year/month/day/hour/minute/seconds are within valid ranges."
            );
            let refused = invoke(online, &date, "12:00", "");
            assert_eq!(refused.code, EXIT_KERYKEION, "{}", refused.stderr);
            assert!(refused.stdout.is_empty());
            assert_eq!(refused.stderr, format!("kerykeion: error: {message}\n"));
            let traced = invoke(online, &date, "12:00", "--traceback");
            assert_eq!(traced.code, EXIT_KERYKEION, "{}", traced.stderr);
            assert!(traced.stdout.is_empty());
            assert_eq!(
                traced.stderr,
                format!(
                    "ValueError: {detail}\n\nThe above exception was the direct cause of the following exception:\n\nKerykeionException: {message}\n"
                )
            );
        }
        // Original argv/recipe parsers still precede the factory CE constructor.
        for (date, time, diagnostic) in [
            (
                "10000-13-01",
                "12:00",
                "month out of range in '10000-13-01'",
            ),
            ("10000-01-01", "25:00", "hour out of range in '25:00'"),
            (
                "10000-13-01",
                "25:00",
                "month out of range in '10000-13-01'",
            ),
            (
                "not-a-date",
                "not-a-time",
                "invalid date 'not-a-date'; expected YYYY-MM-DD (negative year = BCE)",
            ),
            (
                "10000-01-01",
                "not-a-time",
                "invalid time 'not-a-time'; expected HH:MM or HH:MM:SS",
            ),
        ] {
            let parsed = invoke(online, date, time, "");
            assert_eq!(parsed.code, EXIT_INVALID_INPUT);
            assert!(parsed.stdout.is_empty());
            assert_eq!(parsed.stderr, format!("kerykeion: error: {diagnostic}\n"));
            let traced = invoke(online, date, time, "--traceback");
            assert_eq!(traced.code, EXIT_INVALID_INPUT);
            assert!(traced.stdout.is_empty());
            assert_eq!(traced.stderr, format!("ValueError: {diagnostic}\n"));
        }
        // A supported CE year reaches the existing safe-timezone error stage.
        let zone = invoke(online, "9999-01-01", "12:00", "");
        assert_eq!(zone.code, EXIT_KERYKEION);
        assert!(zone.stdout.is_empty());
        assert!(zone.stderr.contains("Unknown timezone: 'Scope/YearLimit'"));
        assert!(!zone.stderr.contains("Invalid birth date/time component"));
    }
}

#[test]
fn natal_inline_online_complete_birth_keeps_source_ce_year_domain() {
    check_online_complete_birth_year_domain(false);
}

#[test]
fn natal_stored_online_complete_birth_keeps_source_ce_year_domain() {
    check_online_complete_birth_year_domain(true);
}

/// The stored natal needs a physical image; the return must reject a missing
/// nation before resolving its own home, clock or session.
#[test]
fn return_rejects_missing_nation_after_loading_profile() {
    let leb_file = std::env::var_os(kerykeion_core::backend::libephemeris::LEB_PATH_ENV)
        .filter(|value| !value.is_empty())
        .or_else(|| external_ephemeris_file("leb/base_core.leb2").map(PathBuf::into_os_string));
    let Some(leb_file) = leb_file else {
        return;
    };
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    let line = "return -s ada --year 1991 --city Rome";
    let (outcome, accounts, clocks) = source_owned_outcome(line, &store, leb_file);
    std::fs::remove_dir_all(&store).ok();
    assert_eq!(outcome.code, EXIT_KERYKEION, "{line}: {}", outcome.stderr);
    assert_eq!(
        outcome.stderr,
        "kerykeion: error: You need to set the nation if you want to use the online mode!\n"
    );
    assert!(outcome.stdout.is_empty());
    assert_eq!(accounts, 0, "{line}");
    assert_eq!(clocks, 0, "{line}");
}

/// Count actual home and clock acquisition without changing process services.
fn source_owned_outcome(
    line: &str,
    store: &Path,
    leb_file: std::ffi::OsString,
) -> (Outcome, usize, usize) {
    use std::{
        ffi::OsString,
        sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        },
    };
    struct Environment {
        root: PathBuf,
        accounts: Arc<AtomicUsize>,
        leb_file: OsString,
    }
    impl crate::invocation_services::CommandEnvironment for Environment {
        fn var_os(&self, key: &str) -> Option<OsString> {
            match key {
                "KERYKEION_BACKEND" => Some("libephemeris".into()),
                "HOME" | "USERPROFILE" | "KERYKEION_EPHE_PATH" => {
                    Some(self.root.clone().into_os_string())
                }
                kerykeion_core::backend::libephemeris::LEB_PATH_ENV => Some(self.leb_file.clone()),
                _ => None,
            }
        }
        fn account_home(
            &self,
            name: Option<&str>,
        ) -> std::result::Result<Option<OsString>, kerykeion_core::platform_home::HomeError>
        {
            assert_eq!(name, None);
            self.accounts.fetch_add(1, Ordering::Relaxed);
            Ok(None)
        }
    }
    struct Clock(Arc<AtomicUsize>);
    impl crate::invocation_services::CommandClock for Clock {
        fn now_utc(&self) -> chrono::DateTime<chrono::Utc> {
            self.0.fetch_add(1, Ordering::Relaxed);
            chrono::DateTime::from_timestamp(0, 0).unwrap()
        }
    }
    let accounts = Arc::new(AtomicUsize::new(0));
    let clocks = Arc::new(AtomicUsize::new(0));
    let services = Arc::new(crate::invocation_services::CommandServices {
        environment: Some(Arc::new(Environment {
            root: store.into(),
            leb_file,
            accounts: accounts.clone(),
        })),
        clock: Some(Arc::new(Clock(clocks.clone()))),
        ..Default::default()
    });
    let outcome = crate::invocation_services::with_services(services, || {
        run_impl(&argv(line), true, Some(store))
    });
    (
        outcome,
        accounts.load(Ordering::Relaxed),
        clocks.load(Ordering::Relaxed),
    )
}
