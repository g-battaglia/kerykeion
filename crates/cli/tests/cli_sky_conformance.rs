//! Sky conformance: sky-command validations match the pin.
//!
//! The reference (`validation/references/reference-cli-sky/cases.json`, dumped by
//! `tools/reference/dump_cli_sky_reference.py` by running the real pinned `sky.py`
//! helpers with stubbed `kerykeion_cli` / `kerykeion` imports, an
//! AST-extracted `normalize_zodiac_type`, queued stub subjects and real
//! system `zoneinfo`, no backend) encodes the `--zodiac` handling, the place
//! resolution, the `--tz` rule, the offset attachment, the wall-clock
//! reading, the range rule, the `voc`/`eclipses`/`phenomena`/
//! `occultations` guards. This suite asserts [`kerykeion_cli::call::cli_sky`]
//! reproduces every case with zero allowances: a changed message is a port
//! defect, because the CLI maps these texts to exit 4 verbatim.

use kerykeion_cli::call::cli_sky::{
    ProfilePlace, attach_tz_offset, check_eclipses_place, check_occultation_moment,
    check_occultation_place, check_occultation_planet, check_occultation_spec,
    check_phenomena_spec, check_voc_moment, check_voc_range, profile_tz, range_query,
    resolve_location, sky_moment, zodiac_kwargs,
};
use kerykeion_core::foundation::error::KerykeionError;
use serde::Deserialize;
use std::collections::HashMap;

#[derive(Deserialize)]
struct Reference {
    cases: HashMap<String, Vec<serde_json::Value>>,
}

fn reference() -> Reference {
    let text = include_str!("../../../validation/references/reference-cli-sky/cases.json");
    serde_json::from_str(text).expect("reference-cli-sky/cases.json parses")
}

fn err_text<T: std::fmt::Debug>(result: Result<T, KerykeionError>) -> String {
    match result.expect_err("reference records an error") {
        KerykeionError::InvalidConfiguration(text) => text,
        other => panic!("expected InvalidConfiguration, got {other:?}"),
    }
}

fn opt_str(value: &serde_json::Value) -> Option<String> {
    match value {
        serde_json::Value::Null => None,
        serde_json::Value::String(text) => Some(text.clone()),
        other => panic!("expected null or string, got {other:?}"),
    }
}

fn opt_f64(value: &serde_json::Value) -> Option<f64> {
    match value {
        serde_json::Value::Null => None,
        serde_json::Value::Number(number) => Some(number.as_f64().expect("f64")),
        other => panic!("expected null or number, got {other:?}"),
    }
}

#[test]
fn zodiac_cases() {
    for record in &reference().cases["zodiac"] {
        let result = zodiac_kwargs(record["zodiac"].as_str(), record["sidereal_mode"].as_str());
        match record.get("ok") {
            Some(ok) => {
                let opts = result.expect("reference records success");
                let map = ok.as_object().expect("options object");
                assert_eq!(
                    opts.zodiac_type,
                    map.get("zodiac_type")
                        .and_then(|v| v.as_str())
                        .map(str::to_owned),
                    "zodiac_type for {}",
                    record["zodiac"]
                );
                assert_eq!(
                    opts.sidereal_mode,
                    map.get("sidereal_mode")
                        .and_then(|v| v.as_str())
                        .map(str::to_owned),
                    "sidereal_mode for {}",
                    record["zodiac"]
                );
            }
            None => assert_eq!(
                err_text(result.map(|_| ())),
                record["err"].as_str().expect("err text")
            ),
        }
    }
}

#[test]
fn location_cases() {
    for record in &reference().cases["location"] {
        // The battery never names a profile together with unknown fields:
        // inline values are JSON nulls, so a queued stub subject is only
        // needed when the profile is read (no inline-complete place and a
        // profile is named). The stub contents live in the dumper; here the
        // profile-supplied values that the reference echoes back as `ok`
        // rebuild the same stub.
        let cmd = record["cmd"].as_str().expect("cmd");
        let require_tz = record["require_tz"].as_bool().expect("require_tz");
        let lat = opt_f64(&record["lat"]);
        let lng = opt_f64(&record["lng"]);
        let tz = record["tz"].as_str();
        let profile = if record["profile"].is_null() {
            None
        } else if lat.is_some() && lng.is_some() && (tz.is_some() || !require_tz) {
            // Fully inline: never reads the profile (asserted by passing None).
            None
        } else {
            match record.get("ok") {
                Some(ok) => {
                    let echoed = ok.as_array().expect("place triple");
                    Some(ProfilePlace {
                        lat: echoed[0].as_f64(),
                        lng: echoed[1].as_f64(),
                        tz: match &echoed[2] {
                            serde_json::Value::Null => None,
                            serde_json::Value::String(_) => {
                                // The stub zone is a runtime value; leak it for the call.
                                let zone: &'static str = Box::leak(
                                    echoed[2].as_str().expect("tz").to_owned().into_boxed_str(),
                                );
                                Some(zone)
                            }
                            other => panic!("unexpected tz {other:?}"),
                        },
                    })
                }
                // Error arms after the inline check read a stub too depleted
                // to fill the gaps; an empty stub reproduces every one (the
                // reference errors name only the wanted fields, never values).
                None => Some(ProfilePlace {
                    lat: None,
                    lng: None,
                    tz: None,
                }),
            }
        };
        let result = resolve_location(profile.as_ref(), lat, lng, tz, cmd, require_tz);
        match record.get("ok") {
            Some(ok) => {
                let place = result.expect("reference records success");
                let echoed = ok.as_array().expect("place triple");
                assert_eq!(
                    place.lat,
                    echoed[0].as_f64().expect("lat"),
                    "lat for {record}"
                );
                assert_eq!(
                    place.lng,
                    echoed[1].as_f64().expect("lng"),
                    "lng for {record}"
                );
                assert_eq!(place.tz.as_deref(), echoed[2].as_str(), "tz for {record}");
            }
            None => assert_eq!(
                err_text(result.map(|_| ())),
                record["err"].as_str().expect("err text"),
                "error for {record}"
            ),
        }
    }
}

#[test]
fn profile_tz_cases() {
    for record in &reference().cases["profile_tz"] {
        // An explicit --tz short-circuits the store; otherwise the profile's
        // zone is the stub's (the reference echoes it back as `ok`).
        let stored = if record["tz"].is_null() && !record["profile"].is_null() {
            record["ok"].as_str().map(|zone| {
                let leaked: &'static str = Box::leak(zone.to_owned().into_boxed_str());
                leaked
            })
        } else {
            None
        };
        let zone = match (stored, record["tz"].as_str()) {
            (Some(stored), None) => profile_tz(Some(stored), None),
            (None, tz) if record["profile"].is_null() => profile_tz(None, tz),
            (None, Some(tz)) => {
                // Explicit --tz with a profile: the store is never read.
                let leaked: &'static str = Box::leak(tz.to_owned().into_boxed_str());
                profile_tz(Some(leaked), Some(tz))
            }
            other => panic!("unexpected profile_tz shape {other:?}"),
        };
        assert_eq!(
            zone.as_deref(),
            record["ok"].as_str(),
            "profile_tz for {record}"
        );
    }
}

#[test]
fn attach_cases() {
    for record in &reference().cases["attach"] {
        let value = record["value"].as_str().expect("value");
        let tz = record["tz"].as_str();
        let result = attach_tz_offset(value, tz, "voc");
        match record.get("ok") {
            Some(ok) => assert_eq!(
                result.expect("reference records success"),
                ok.as_str().expect("attached"),
                "attach for {record}"
            ),
            None => assert_eq!(
                err_text(result.map(|_| ())),
                record["err"].as_str().expect("err text")
            ),
        }
    }
}

#[test]
fn moment_cases() {
    for record in &reference().cases["moment"] {
        let value = opt_str(&record["value"]);
        let tz = record["tz"].as_str();
        let result = sky_moment(value.as_deref(), "sun-times", tz);
        match record.get("ok") {
            Some(ok) => {
                let moment = result.expect("reference records success");
                assert_eq!(moment.isoformat(), ok["iso"].as_str().expect("iso"));
                assert_eq!(moment.is_aware(), ok["aware"].as_bool().expect("aware"));
            }
            None => assert_eq!(
                err_text(result.map(|_| ())),
                record["err"].as_str().expect("err text")
            ),
        }
    }
}

#[test]
fn range_query_cases() {
    for record in &reference().cases["range_query"] {
        let result = range_query(
            "lunations",
            record["from"].as_str(),
            record["to"].as_str(),
            record["zodiac"].as_str(),
            record["sidereal_mode"].as_str(),
        );
        match record.get("ok") {
            Some(ok) => {
                let query = result.expect("reference records success");
                let echoed = ok.as_array().expect("range triple");
                assert_eq!(query.start, echoed[0].as_str().expect("from"));
                assert_eq!(query.end, echoed[1].as_str().expect("to"));
                let extra = echoed[2].as_object().expect("extra");
                assert_eq!(
                    query.zodiac_type,
                    extra
                        .get("zodiac_type")
                        .and_then(|v| v.as_str())
                        .map(str::to_owned)
                );
                assert_eq!(
                    query.sidereal_mode,
                    extra
                        .get("sidereal_mode")
                        .and_then(|v| v.as_str())
                        .map(str::to_owned)
                );
            }
            None => assert_eq!(
                err_text(result.map(|_| ())),
                record["err"].as_str().expect("err text")
            ),
        }
    }
}

#[test]
fn voc_cases() {
    for record in &reference().cases["voc"] {
        let result = if record.get("to").is_some() {
            check_voc_range(
                record["from"].as_str().is_some(),
                record["to"].as_str().is_some(),
            )
        } else {
            // The moment arm reads the resolved --tz (none here because there is no profile).
            check_voc_moment(false)
        };
        assert_eq!(
            result.expect_err("reference records refusal"),
            record["err"].as_str().expect("err text")
        );
    }
    check_voc_range(true, true).expect("range given");
    check_voc_moment(true).expect("tz given");
}

#[test]
fn sky_guard_cases() {
    for record in &reference().cases["eclipses"] {
        assert_eq!(
            check_eclipses_place(
                opt_f64(&record["lat"]).is_some(),
                opt_f64(&record["lng"]).is_some()
            )
            .expect_err("reference records refusal"),
            record["err"].as_str().expect("err text")
        );
    }
    for record in &reference().cases["phenomena"] {
        assert_eq!(
            check_phenomena_spec(
                record["profile"]
                    .as_str()
                    .is_some_and(|profile| !profile.is_empty())
            )
            .expect_err("reference records refusal"),
            record["err"].as_str().expect("err text")
        );
    }
    for record in &reference().cases["occultations"] {
        // Each record targets one guard: profile, planet, coordinate pair, or stored moment.
        let result = if record["profile"].is_null() {
            check_occultation_spec(false)
        } else if record.get("planet").is_some_and(|v| v.is_null()) {
            check_occultation_planet(false)
        } else if record.get("lat").is_some_and(|v| !v.is_null()) {
            check_occultation_place(
                opt_f64(&record["lat"]).is_some(),
                opt_f64(&record["lng"]).is_some(),
            )
        } else {
            check_occultation_moment(false)
        };
        assert_eq!(
            result.expect_err("reference records refusal"),
            record["err"].as_str().expect("err text"),
            "occultations for {record}"
        );
    }
    check_occultation_moment(true).expect("julian day given");
}
