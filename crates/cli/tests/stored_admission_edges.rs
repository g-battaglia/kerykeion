//! Ordinary stored-model values and invalid inputs without validator-layout emulation.

use kerykeion_cli::call::cli_introspect::{CliAnnotation, CoercedValue, coerce_value_with_reader};
use kerykeion_core::foundation::error::KerykeionError;
use serde_json::{Value, json};
use std::cell::Cell;
use std::path::Path;

/// Exercise the existing nominal file route with owned JSON, never a calculation.
fn admit(model: &str, document: &Value) -> Result<CoercedValue, KerykeionError> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let reads = Cell::new(0);
    let result = coerce_value_with_reader(
        &CliAnnotation::Model(model.into()),
        path.to_str().unwrap(),
        &|selected: &Path| {
            assert_eq!(selected, path);
            reads.set(reads.get() + 1);
            Ok(document.to_string())
        },
    );
    assert_eq!(reads.get(), 1);
    result
}

fn profection_year() -> Value {
    json!({"age":0,"house":1,"sign":"Ari","lord":"Mars",
        "year_start":"2000-01-01","year_end":"2001-01-01"})
}

fn firdaria() -> Value {
    let period = json!({
        "lord":"owned major lord","years":"10","age_start":"0","age_end":"10",
        "start":"owned start","end":"owned end","sub_periods":[{
            "lord":"Sun","start":"owned sub start","end":"owned sub end"}]});
    json!({"is_diurnal":"true","current_sub":null,"current":period.clone(),"periods":[period]})
}

fn zodiacal_period() -> Value {
    json!({"sign":"Ari","level":1,"start":"2024-01-01",
        "end":"2025-01-01","years":25.0})
}

fn zodiacal() -> Value {
    let mut period = zodiacal_period();
    period["subperiods"] = json!([zodiacal_period()]);
    json!({"lot":"fortune","lot_sign":"Leo","lot_degree":120.0,
        "periods":[period.clone()],"current_path":[period]})
}

fn moon() -> Value {
    json!({"timestamp":0,"datestamp":"owned","moon":{},"sun":{}})
}

fn aspect() -> Value {
    json!({"p1_name":"Mars","p1_owner":"Moving","p1_abs_pos":"1.0",
        "p2_name":"Moon","p2_owner":"Natal","p2_abs_pos":"2.0",
        "aspect":"square","orbit":"1.25","aspect_degrees":"90",
        "diff":"89.0","p1":"4","p2":"1","p1_speed":true,
        "p2_speed":false,"aspect_movement":"Applying"})
}

fn chart(dual: bool) -> Value {
    // Reuse the already admitted stored subject used by the original nominal
    // chart tests. No subject factory or ephemeris provider is invoked.
    let subject: Value = serde_json::from_str(include_str!(
        "../../../validation/references/reference-aspects/first_subject.json"
    ))
    .unwrap();
    let mut document = json!({
        "chart_type":if dual {"Synastry"} else {"Natal"},"aspects":[],
        "element_distribution":{"fire":25.0,"earth":3.0,"air":2.0,"water":1.0,
            "fire_percentage":10,"earth_percentage":20,"air_percentage":30,"water_percentage":40},
        "quality_distribution":{"cardinal":1.5,"fixed":2.5,"mutable":3.5,
            "cardinal_percentage":10,"fixed_percentage":20,"mutable_percentage":70},
        "active_points":["Sun","caller catalog star"],
        "active_aspects":[{"name":"conjunction","orb":6.0}]});
    if dual {
        document["first_subject"] = subject.clone();
        document["second_subject"] = subject;
    } else {
        document["subject"] = subject;
    }
    document
}

#[test]
fn stored_solar_thresholds_keep_positive_domains_and_widening_rule() {
    for valid in [
        json!({}),
        json!({"cazimi_deg":"1.0","combust_deg":2,"under_beams_deg":"3"}),
    ] {
        assert!(admit("SolarPhaseThresholdsModel", &valid).is_ok());
    }
    for invalid in [
        json!({"cazimi_deg":0}),
        json!({"combust_deg":"bad"}),
        json!({"under_beams_deg":-1}),
        json!({"cazimi_deg":9,"combust_deg":8.5,"under_beams_deg":17}),
    ] {
        assert!(admit("SolarPhaseThresholdsModel", &invalid).is_err());
    }
}

#[test]
fn stored_timing_nested_literals_and_explicit_null_lists_are_checked() {
    let firdaria = firdaria();
    let profections = json!({"current":profection_year(),"years":[profection_year()]});
    let zodiacal = zodiacal();
    for (name, valid) in [
        ("FirdariaModel", &firdaria),
        ("ProfectionsModel", &profections),
        ("ZodiacalReleasingModel", &zodiacal),
    ] {
        assert!(admit(name, valid).is_ok());
    }
    for (name, valid, pointer, invalid_value) in [
        (
            "FirdariaModel",
            &firdaria,
            "/current/sub_periods/0/lord",
            json!("Earth"),
        ),
        (
            "FirdariaModel",
            &firdaria,
            "/current/sub_periods",
            Value::Null,
        ),
        ("FirdariaModel", &firdaria, "/periods", Value::Null),
        (
            "ProfectionsModel",
            &profections,
            "/current/lord",
            json!("Earth"),
        ),
        ("ProfectionsModel", &profections, "/years", Value::Null),
        (
            "ZodiacalReleasingModel",
            &zodiacal,
            "/lot_sign",
            json!("owned sign"),
        ),
        (
            "ZodiacalReleasingModel",
            &zodiacal,
            "/periods/0/subperiods/0/sign",
            json!("owned sign"),
        ),
        ("ZodiacalReleasingModel", &zodiacal, "/periods", Value::Null),
        (
            "ZodiacalReleasingModel",
            &zodiacal,
            "/current_path",
            Value::Null,
        ),
        (
            "ZodiacalReleasingModel",
            &zodiacal,
            "/periods/0/subperiods",
            Value::Null,
        ),
    ] {
        let mut invalid = valid.clone();
        *invalid.pointer_mut(pointer).unwrap() = invalid_value;
        assert!(admit(name, &invalid).is_err(), "{name}: {pointer}");
    }
}

#[test]
fn stored_moon_times_require_valid_aware_datetimes_and_durations() {
    assert!(admit("MoonPhaseOverviewModel", &moon()).is_ok());
    for duration in [json!(0), json!(1), json!("PT1.25S"), json!("01:02:03")] {
        let mut valid = moon();
        valid["sun"]["day_length"] = duration;
        valid["sun"]["sunrise"] = json!("2025-01-01T06:00:00+01:00");
        valid["sun"]["sunset"] = json!("2025-01-01T18:00:00Z");
        valid["sun"]["solar_noon"] = Value::Null;
        assert!(admit("MoonPhaseOverviewModel", &valid).is_ok());
    }
    for (field, value) in [
        ("sunrise", json!("2023-13-01")),
        ("sunset", json!("2025-01-01T25:00:00+00:00")),
        ("solar_noon", json!("0000-01-01T00:00:00Z")),
        ("sunrise", json!("2025-01-01T06:00:00")),
        ("sunset", json!(true)),
        ("solar_noon", json!("bad")),
        ("day_length", json!("bad")),
        ("day_length", json!({})),
        ("day_length", json!(false)),
        ("day_length", json!(true)),
    ] {
        let mut invalid = moon();
        invalid["sun"][field] = value;
        assert!(
            admit("MoonPhaseOverviewModel", &invalid).is_err(),
            "sun.{field}"
        );
    }
}

#[test]
fn stored_chart_aspects_keep_shape_literal_and_numeric_admission() {
    for (name, dual) in [
        ("SingleChartDataModel", false),
        ("DualChartDataModel", true),
    ] {
        let valid = chart(dual);
        assert!(admit(name, &valid).is_ok());
        for aspect in [
            Value::Null,
            json!({}),
            json!({"name":"caller unknown aspect","orb":6.0}),
            json!({"name":"conjunction","orb":"bad"}),
        ] {
            let mut invalid = valid.clone();
            invalid["active_aspects"] = json!([aspect]);
            assert!(admit(name, &invalid).is_err());
        }
        let mut invalid = valid;
        invalid["aspects"] = json!([{}]);
        assert!(admit(name, &invalid).is_err());
    }
}

#[test]
fn stored_nested_required_children_cannot_be_defaulted_away() {
    for (name, valid, pointer) in [
        ("FirdariaModel", firdaria(), "/current"),
        ("FirdariaModel", firdaria(), "/periods/0"),
        ("FirdariaModel", firdaria(), "/current/sub_periods/0"),
        (
            "ProfectionsModel",
            json!({"current":profection_year()}),
            "/current",
        ),
        (
            "ProfectionsModel",
            json!({"current":profection_year(),"years":[profection_year()]}),
            "/years/0",
        ),
        ("ZodiacalReleasingModel", zodiacal(), "/periods/0"),
        (
            "ZodiacalReleasingModel",
            zodiacal(),
            "/periods/0/subperiods/0",
        ),
        (
            "TransitMomentModel",
            json!({"date":"owned date","aspects":[aspect()]}),
            "/aspects/0",
        ),
        (
            "TransitsTimeRangeModel",
            json!({"transits":[{"date":"owned date","aspects":[]}]}),
            "/transits/0",
        ),
        (
            "DominantsModel",
            json!({"strategy_name":"custom","planets":[{"name":"Synthetic","score":-2.5,"percentage":1,"rank":-7,"is_dominant":false}]}),
            "/planets/0",
        ),
        (
            "HoraryIndicatorsModel",
            json!({"querent":{"house":1},"quesited":{"house":7}}),
            "/querent",
        ),
    ] {
        assert!(admit(name, &valid).is_ok());
        let mut invalid = valid;
        *invalid.pointer_mut(pointer).unwrap() = json!({});
        assert!(admit(name, &invalid).is_err(), "{name}: {pointer}");
    }
}

#[test]
fn stored_horary_literals_remain_checked() {
    let valid = json!({"querent":{"house":1},"quesited":{"house":7},
        "considerations":[{"key":"asc_early_degree","status":"caution"}],
        "mutual_receptions":[{"first_planet":"Sun","second_planet":"Moon","reception_type":"domicile"}]});
    assert!(admit("HoraryIndicatorsModel", &valid).is_ok());
    for (pointer, value) in [
        ("/quesited/sign", json!("bad")),
        ("/considerations/0/key", json!("bad")),
        ("/considerations/0/status", Value::Null),
        ("/mutual_receptions/0/first_planet", json!("Pluto")),
        ("/mutual_receptions/0/reception_type", json!("bad")),
    ] {
        let mut invalid = valid.clone();
        // The optional sign is absent from the valid model.
        if pointer == "/quesited/sign" {
            invalid["quesited"]["sign"] = value;
        } else {
            *invalid.pointer_mut(pointer).unwrap() = value;
        }
        assert!(admit("HoraryIndicatorsModel", &invalid).is_err());
    }
}

#[test]
fn stored_firdaria_ordinary_integer_strings_preserve_values() {
    use kerykeion_core::foundation::model_validation::document::firdaria_from_raw_model_document;
    for text in ["1", "+1", " 1 ", "1.0", "0_1", "0001"] {
        let input = kerykeion_core::foundation::json::Value::from_value(json!({
            "is_diurnal":true,"current":{"lord":"Sun","years":text,
                "age_start":0,"age_end":1,"start":"START","end":"END"}}));
        let before = input.clone();
        let admitted = firdaria_from_raw_model_document(&input).unwrap();
        let field = |value: &kerykeion_core::foundation::json::Value, name: &str| {
            let kerykeion_core::foundation::json::Value::Object(fields) = value else {
                panic!("stored model object");
            };
            fields
                .iter()
                .find(|(key, _)| key == name)
                .unwrap()
                .1
                .clone()
        };
        let years = field(&field(&admitted, "current"), "years");
        let kerykeion_core::foundation::json::Value::Integer(value) = years else {
            panic!("stored normalized integer");
        };
        assert_eq!(value.to_string(), "1");
        assert_eq!(input, before);
    }
}

#[test]
fn inline_model_items_never_become_inner_file_reads() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let raw = json!([path.to_str().unwrap()]).to_string();
    let reads = Cell::new(0);
    let reader = |_: &Path| {
        reads.set(reads.get() + 1);
        Err(std::io::Error::other("inline items must not read files"))
    };
    for inner in [
        CliAnnotation::Subject,
        CliAnnotation::Model("AstrologicalSubjectModel".into()),
        CliAnnotation::Model("CompositeSubjectModel".into()),
        CliAnnotation::Model("PlanetReturnModel".into()),
    ] {
        assert!(
            coerce_value_with_reader(&CliAnnotation::List(Box::new(inner)), &raw, &reader).is_err()
        );
    }
    let other = CliAnnotation::List(Box::new(CliAnnotation::Model("OtherModel".into())));
    let object = json!({"unchanged":[1,null,"text"]});
    assert_eq!(
        coerce_value_with_reader(&other, &json!([object.clone()]).to_string(), &reader).unwrap(),
        CoercedValue::List(vec![CoercedValue::Json(object)])
    );
    assert_eq!(
        coerce_value_with_reader(&other, &raw, &reader).unwrap(),
        CoercedValue::List(vec![CoercedValue::Json(json!(path.to_str().unwrap()))])
    );
    assert_eq!(reads.get(), 0);
}

#[test]
fn stored_subject_lists_keep_the_existing_sidereal_model_rule() {
    let subject: Value = serde_json::from_str(include_str!(
        "../../../validation/references/reference-aspects/first_subject.json"
    ))
    .unwrap();
    let annotation = CliAnnotation::List(Box::new(CliAnnotation::Subject));
    let reader =
        |_: &Path| -> std::io::Result<String> { panic!("inline subjects do not read files") };
    assert!(
        coerce_value_with_reader(&annotation, &json!([subject.clone()]).to_string(), &reader)
            .is_ok()
    );
    let mut invalid = subject;
    invalid["zodiac_type"] = json!("Sidereal");
    invalid["sidereal_mode"] = Value::Null;
    assert!(coerce_value_with_reader(&annotation, &json!([invalid]).to_string(), &reader).is_err());
}
