//! Rust API equivalence and ergonomics over owned synthetic inputs.
//! These tests prove delegation, not astronomical accuracy or Python binding parity.

mod angles_acg_contracts;
mod aspect_chart_data_contracts;
mod aspect_contracts;
#[cfg(feature = "libephemeris")]
mod backend_diagnostics_contracts;
#[cfg(feature = "libephemeris")]
mod backend_identity_contracts;
mod chart_data_house_contracts;
mod chart_drawer_contracts;
mod classic_wheel_contracts;
mod composite_contracts;
mod data_setup_contracts;
mod dominants_dignities_contracts;
mod eclipse_visibility_contracts;
mod ephemeris_facade_contracts;
mod ephemeris_frame_contracts;
mod error_contracts;
mod exports_contracts;
mod final_chart_contracts;
mod fixed_star_contracts;
mod horary_contracts;
mod info_settings_contracts;
mod ingress_search_contracts;
mod location_contracts;
mod lunar_contracts;
mod model_admission_contracts;
mod model_contracts;
mod planetary_subject_contracts;
mod predictive_context_contracts;
mod primary_mundane_contracts;
mod progression_search_contracts;
mod public_constants;
mod relationship_contracts;
mod renderer_annotation_contracts;
mod renderer_detail_contracts;
mod report_contracts;
mod returns_contracts;
mod series_settings_contracts;
mod solar_clock_contracts;
mod station_admission_contracts;
mod subject_builder_contracts;
mod subject_enrichment_contracts;
mod subject_ingress_contracts;
mod subject_presentation_contracts;
mod subject_production_contracts;
mod support;
mod svg_resource_contracts;
mod time_contracts;
mod transit_grid_contracts;
mod utility_admission_contracts;
mod variant_contracts;
mod vedic_timing_contracts;
use chrono::{DateTime, NaiveDateTime, Utc};
use kerykeion_core::foundation::enums::ZodiacType;
use kerykeion_core::foundation::points::AstrologicalPoint;
use kerykeion_core::foundation::systems::{HouseSystem, Perspective, SiderealMode};
use kerykeion_core::rendering::charts::ChartStyle;
use kerykeion_core::sky::heliacal::HeliacalObservation;
use kerykeion_core::subjects::chart_data::{self, ChartType, DistributionMethod};
use kerykeion_core::subjects::composite::CompositeHouseAnchor;
use kerykeion_core::subjects::location::{
    CitySearchQuery, GeonamesTransport, TimezoneQuery, TransportError,
};
use kerykeion_core::subjects::subject::{self, BirthData, CurrentData, IsoUtcData};
use kerykeion_core::techniques::returns::{ReturnSubject, ReturnType};
use kerykeion_core::{
    AstrologicalSubjectFactory, ChartData, ChartDataFactory, ChartDataOptions, ChartDrawer,
    ChartDrawerOptions, Subject, SvgRenderOptions,
};
use std::cell::Cell;
use support::SyntheticBackend;

#[test]
fn transit_aspect_list_exposes_the_same_arithmetic_error_on_both_paths() {
    use kerykeion_core::rendering::aspect_grids::{
        AspectListError, TransitAspectListOptions, draw_transit_aspect_list,
    };
    use kerykeion_core::rendering::charts::wheel::aspect_primitives::ArithmeticError;

    let options = TransitAspectListOptions {
        line_height: 0,
        ..TransitAspectListOptions::default()
    };
    let error: ArithmeticError =
        draw_transit_aspect_list("Transit", &[], &[], &options).unwrap_err();
    let ArithmeticError::ZeroDivision(message) = error else {
        panic!("expected the transit aspect list division error: {error:?}");
    };
    assert_eq!(message, "division by zero");
    assert_eq!(error, AspectListError::ZeroDivision(message));
}

#[test]
fn prepared_subject_late_selection_uses_existing_pipeline_and_reader() {
    let backend = SyntheticBackend::default();
    let prepared = subject::PreparedSubject::from_civil_offset(&input(), 0).unwrap();
    let mut selected = false;
    let mut read = false;
    let result = prepared.calculate_with_late_star_selection(
        &backend,
        |_| Ok(()),
        |_, native| Ok(native),
        Some(&mut |name, query, _| {
            read = true;
            assert_eq!((name, query), ("Regulus", "Regulus"));
            Ok(None)
        }),
        Some(&mut || {
            selected = true;
            assert_eq!(backend.calls.get(), 1); // houses, before any planet
            Ok(vec!["Regulus".into()])
        }),
    );
    assert!(result.result.is_ok());
    assert!(selected && read);
}

#[test]
fn prepared_subject_post_star_cleanup_is_available_without_python() {
    use std::cell::RefCell;
    use std::collections::HashMap;
    let backend = SyntheticBackend::default();
    let prepared = subject::PreparedSubject::from_civil_offset(&input(), 0).unwrap();
    let mapping: RefCell<HashMap<String, Option<String>>> = RefCell::new(HashMap::from([(
        "_active_fixed_stars".into(),
        Some("raw".into()),
    )]));
    let outcome = prepared.calculate_with_star_hooks(
        &backend,
        |_| Ok(()),
        |_, native| Ok(native),
        None,
        None,
        Some(&mut || {
            mapping.borrow_mut().remove("_active_fixed_stars");
            Ok(())
        }),
    );
    assert!(outcome.result.is_ok());
    assert!(mapping.borrow().is_empty());
}

#[test]
fn prepared_subject_raw_projection_is_available_without_python() {
    let backend = SyntheticBackend::default();
    let prepared = subject::PreparedSubject::from_civil_offset(&input(), 0).unwrap();
    let mut projected = false;
    let mut callback = || {
        projected = true;
        Ok(())
    };
    let result = prepared.calculate_with_projection(
        &backend,
        |_| Ok(()),
        |_, native| Ok(native),
        None,
        subject::preparation::CalculationHooks {
            ayanamsa: Some(&mut callback),
            ..Default::default()
        },
    );
    assert!(result.result.is_ok());
    assert!(projected);
}

#[test]
fn shared_weekday_policy_is_available_without_python() {
    use kerykeion_core::foundation::time::{
        JulianWeekday, julian_weekday_index, weekday_from_julian_day,
    };
    struct Scalar;
    impl JulianWeekday for Scalar {
        type Number = f64;
        type Index = i64;
        type Floor = ();
        type Error = std::convert::Infallible;
        fn prepare_floor(&self) -> Result<(), Self::Error> {
            Ok(())
        }
        fn add_half(&self, value: f64) -> Result<f64, Self::Error> {
            Ok(value + 0.5)
        }
        fn floor_int(&self, (): (), value: f64) -> Result<i64, Self::Error> {
            Ok(value.floor() as i64)
        }
        fn modulo_seven(&self, value: i64) -> Result<i64, Self::Error> {
            Ok(value.rem_euclid(7))
        }
    }
    assert_eq!(julian_weekday_index(&Scalar, -2.5).unwrap(), 5);
    assert_eq!(weekday_from_julian_day(-2.5), "Saturday");
}

#[test]
fn birth_constructor_stage_reuses_existing_typed_validation_and_retains_unused_definition() {
    let data = BirthData {
        custom_ayanamsa_t0: Some(2451545.0),
        custom_ayanamsa_ayan_t0: Some(-0.0),
        calculate_dignities: true,
        calculate_nutation: true,
        ..BirthData::default()
    };
    let config = kerykeion_core::subjects::subject_configuration::from_birth_data(&data).unwrap();
    assert_eq!(config.custom_ayanamsa_t0, data.custom_ayanamsa_t0);
    assert_eq!(
        config.custom_ayanamsa_ayan_t0.unwrap().to_bits(),
        (-0.0_f64).to_bits()
    );
    let user = BirthData {
        zodiac_type: ZodiacType::Sidereal,
        sidereal_mode: Some(SiderealMode::User),
        ..BirthData::default()
    };
    assert!(
        kerykeion_core::subjects::subject_configuration::from_birth_data(&user)
            .unwrap_err()
            .to_string()
            .contains("Sidereal mode 'USER' requires both")
    );
}

#[test]
fn selected_calendar_transport_shares_existing_floor_and_inverse_owners() {
    use kerykeion_core::backend::calendar;
    for name in ["gregorian", "julian"] {
        let jd = calendar::julday(2000, 1, 1, 12.0, name).unwrap();
        let fractional = calendar::julday_real(2000.0, 1.0, 1.5, 0.0, name).unwrap();
        assert_eq!(jd, fractional);
        assert_eq!(calendar::revjul(jd, name).unwrap(), (2000, 1, 1, 12.0));
    }
}

#[test]
fn selected_calendar_transport_retains_conflicting_error_precedence() {
    use kerykeion_core::backend::calendar;
    assert!(
        calendar::julday(2000, 0, 1, f64::NAN, "bad")
            .unwrap_err()
            .to_string()
            .contains("finite number")
    );
    assert!(
        calendar::julday(2000, 0, 1, 0.0, "bad")
            .unwrap_err()
            .to_string()
            .contains("month must")
    );
    assert!(
        calendar::julday_real(f64::NAN, 0.0, 1.0, 0.0, "bad")
            .unwrap_err()
            .to_string()
            .contains("unknown julday calendar")
    );
    assert!(
        calendar::revjul(f64::NAN, "bad")
            .unwrap_err()
            .to_string()
            .contains("finite number")
    );
}

#[test]
fn typed_configuration_consumes_shared_default_and_user_policy() {
    use kerykeion_core::subjects::subject::ChartConfiguration;
    let config = ChartConfiguration {
        zodiac_type: ZodiacType::Sidereal,
        ..ChartConfiguration::default()
    }
    .validate_with_nakshatra_flag(false)
    .unwrap();
    assert_eq!(config.sidereal_mode, Some(SiderealMode::FaganBradley));
    let user = ChartConfiguration {
        zodiac_type: ZodiacType::Sidereal,
        sidereal_mode: Some(SiderealMode::User),
        ..ChartConfiguration::default()
    };
    assert!(
        user.validate_with_nakshatra_flag(false)
            .unwrap_err()
            .to_string()
            .contains("Sidereal mode 'USER' requires both")
    );
    let nakshatra = ChartConfiguration {
        nakshatra_ayanamsa: Some(SiderealMode::User),
        ..ChartConfiguration::default()
    };
    assert!(
        nakshatra
            .clone()
            .validate_with_nakshatra_flag(true)
            .unwrap_err()
            .to_string()
            .contains("nakshatra_ayanamsa='USER' requires both")
    );
    assert!(nakshatra.validate_with_nakshatra_flag(false).is_ok());
}

#[test]
fn typed_configuration_half_definition_boundary_remains_explicit() {
    let config = kerykeion_core::subjects::subject::ChartConfiguration {
        custom_ayanamsa_t0: Some(1.0),
        ..Default::default()
    };
    assert!(
        config
            .validate_with_nakshatra_flag(false)
            .unwrap_err()
            .to_string()
            .contains("must be both set or both None")
    );
}

fn local() -> NaiveDateTime {
    "1990-06-15T12:30:00".parse().unwrap()
}
fn input() -> BirthData {
    BirthData {
        name: "Ada".into(),
        year: Some(1990),
        month: Some(6),
        day: Some(15),
        hour: Some(12),
        minute: Some(30),
        lat: Some(45.13),
        lng: Some(10.02),
        tz_str: Some("Europe/Rome".into()),
        active_points: Some(vec![AstrologicalPoint::Sun, AstrologicalPoint::Moon]),
        ..BirthData::default()
    }
}

#[test]
fn supplied_subject_moment_reaches_existing_executor_without_recomputation() {
    let backend = SyntheticBackend::default();
    let data = input();
    let supplied = kerykeion_core::foundation::time::ResolvedMoment {
        julian_day: 2450000.25,
        local_iso: "1990-06-15T12:30:00+02:00".into(),
        utc_iso: "1990-06-15T10:30:00+00:00".into(),
    };
    let prepared = subject::PreparedSubject::from_resolved_moment(&data, supplied.clone()).unwrap();
    assert_eq!(prepared.julian_day(), supplied.julian_day);
    let calculated = prepared.calculate(&backend).result.unwrap();
    assert_eq!(calculated.julian_day, supplied.julian_day);
    assert_eq!(calculated.iso_formatted_local_datetime, supplied.local_iso);
    assert_eq!(calculated.iso_formatted_utc_datetime, supplied.utc_iso);
    assert!(backend.calls.get() > 0);
}

#[test]
fn supplied_subject_moment_keeps_checked_boundary_errors() {
    let mut data = input();
    let moment = kerykeion_core::foundation::time::ResolvedMoment {
        julian_day: f64::NAN,
        local_iso: "invalid".into(),
        utc_iso: "raw".into(),
    };
    let error = subject::PreparedSubject::from_resolved_moment(&data, moment).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("resolved Julian day must be finite")
    );
    data.year = Some(-1);
    let moment = kerykeion_core::foundation::time::ResolvedMoment {
        julian_day: 123.25,
        local_iso: "opaque BCE helper local result".into(),
        utc_iso: "opaque BCE helper UTC result".into(),
    };
    assert_eq!(
        subject::PreparedSubject::from_resolved_moment(&data, moment)
            .unwrap()
            .julian_day(),
        123.25
    );
}
fn subjects() -> (Subject, Subject) {
    subjects_with_points(vec![AstrologicalPoint::Sun, AstrologicalPoint::Moon])
}

/// Request V2's points explicitly without broadening unrelated API fixtures.
fn subjects_with_points(active_points: Vec<AstrologicalPoint>) -> (Subject, Subject) {
    let backend = SyntheticBackend::default();
    let mut data = input();
    data.active_points = Some(active_points);
    let first = subject::create_subject(&backend, &data).unwrap();
    data.name = "Grace".into();
    data.year = Some(1992);
    (first, subject::create_subject(&backend, &data).unwrap())
}
struct NoLookup(Cell<usize>);
impl GeonamesTransport for NoLookup {
    fn search_city(&self, _: &CitySearchQuery) -> Result<serde_json::Value, TransportError> {
        self.0.set(self.0.get() + 1);
        panic!("unexpected city lookup")
    }
    fn timezone_for(&self, _: &TimezoneQuery) -> Result<serde_json::Value, TransportError> {
        self.0.set(self.0.get() + 1);
        panic!("unexpected timezone lookup")
    }
}

struct Lookup(Cell<usize>);
impl GeonamesTransport for Lookup {
    fn search_city(&self, _: &CitySearchQuery) -> Result<serde_json::Value, TransportError> {
        self.0.set(self.0.get() + 1);
        Ok(
            serde_json::json!({"geonames":[{"name":"Rome","countryCode":"IT","lat":"41.9","lng":"12.5"}]}),
        )
    }
    fn timezone_for(&self, _: &TimezoneQuery) -> Result<serde_json::Value, TransportError> {
        self.0.set(self.0.get() + 1);
        Ok(serde_json::json!({"timezoneId":"Europe/Rome"}))
    }
}

#[test]
fn all_builders_defer_lookup_and_online_birth_delegates_once() {
    let backend = SyntheticBackend::default();
    let transport = Lookup(Cell::new(0));
    let factory = AstrologicalSubjectFactory::new(&backend).with_transport(&transport);
    let builder = factory
        .birth_data("Ada", local())
        .city("Rome")
        .nation("IT")
        .geonames_username("synthetic-test-user")
        .cache_expire_after_days(0)
        .active_points(input().active_points.unwrap());
    let _iso = factory.iso_utc_time("Ada", "not parsed yet").city("Rome");
    let _current = factory.current_time("Ada").city("Rome");
    assert_eq!(backend.calls.get(), 0);
    assert_eq!(transport.0.get(), 0);
    let got = builder.build().unwrap();
    assert_eq!(transport.0.get(), 2);
    let data = BirthData {
        city: Some("Rome".into()),
        nation: Some("IT".into()),
        online: true,
        geonames_username: Some("synthetic-test-user".into()),
        cache_expire_after_days: Some(0),
        lng: None,
        lat: None,
        tz_str: None,
        ..input()
    };
    assert_eq!(
        got,
        subject::create_subject_with_transport(&backend, &data, &transport).unwrap()
    );
    assert_eq!(transport.0.get(), 4);
}

#[test]
fn unconfigured_lookup_is_refused_without_calculating() {
    let backend = SyntheticBackend::default();
    let got = AstrologicalSubjectFactory::new(&backend)
        .birth_data("Ada", local())
        .city("Rome")
        .geonames_username("synthetic-test-user")
        .cache_expire_after_days(0)
        .build();
    let data = BirthData {
        online: true,
        city: Some("Rome".into()),
        lng: None,
        lat: None,
        tz_str: None,
        geonames_username: Some("synthetic-test-user".into()),
        cache_expire_after_days: Some(0),
        ..input()
    };
    assert_eq!(
        got,
        subject::create_subject_with_transport(
            &backend,
            &data,
            &kerykeion_core::subjects::location::SealedTransport
        )
    );
    assert!(got.is_err());
    assert_eq!(backend.calls.get(), 0);
}

#[test]
fn default_save_uses_the_child_home_without_global_env_mutation() {
    if std::env::var_os("KERYKEION_RUST_API_SAVE_CHILD").is_some() {
        let (first, _) = subjects();
        let data = ChartDataFactory::new().natal(&first).unwrap();
        let drawer = ChartDrawer::new(&data).unwrap();
        let written = drawer.save_svg().unwrap();
        assert_eq!(
            written.parent().unwrap(),
            std::path::Path::new(&std::env::var_os("HOME").unwrap())
        );
        assert_eq!(
            std::fs::read_to_string(written).unwrap(),
            drawer.render().unwrap().svg
        );
        for (written, expected) in [
            (
                drawer.save_wheel_svg().unwrap(),
                drawer.render_wheel().unwrap().svg,
            ),
            (
                drawer.save_aspect_grid_svg().unwrap(),
                drawer.render_aspect_grid().unwrap().svg,
            ),
        ] {
            assert_eq!(
                written.parent().unwrap(),
                std::path::Path::new(&std::env::var_os("HOME").unwrap())
            );
            assert_eq!(std::fs::read_to_string(written).unwrap(), expected);
        }
        return;
    }
    let directory = std::env::temp_dir().join(format!(
        "kerykeion-rust-default-save-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&directory).unwrap();
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "default_save_uses_the_child_home_without_global_env_mutation",
        ])
        .env("KERYKEION_RUST_API_SAVE_CHILD", "1")
        .env("HOME", &directory)
        .env("USERPROFILE", &directory)
        .output()
        .unwrap();
    std::fs::remove_dir_all(directory).unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn typed_common_flow_is_lazy_and_equivalent() {
    let backend = SyntheticBackend::default();
    let transport = NoLookup(Cell::new(0));
    let factory = AstrologicalSubjectFactory::new(&backend).with_transport(&transport);
    let builder = factory
        .birth_data("Ada", local())
        .latitude(45.13)
        .longitude(10.02)
        .timezone("Europe/Rome")
        .online(false)
        .active_points([AstrologicalPoint::Sun, AstrologicalPoint::Moon]);
    assert_eq!(backend.calls.get(), 0);
    assert_eq!(transport.0.get(), 0);
    let subject = builder.build().unwrap();
    assert_eq!(
        subject,
        subject::create_subject(&backend, &input()).unwrap()
    );
    let calls = backend.calls.get();
    let data = ChartDataFactory::new().natal(&subject).unwrap();
    assert_eq!(
        data,
        chart_data::create_natal_chart_data(&subject, &ChartDataOptions::with_defaults()).unwrap()
    );
    let drawer = ChartDrawer::new(&data).unwrap();
    let svg = drawer.render().unwrap();
    let explicit = ChartDrawer::with_options(&data, ChartDrawerOptions::default())
        .unwrap()
        .render_with_options(&SvgRenderOptions::default())
        .unwrap();
    assert_eq!(svg.svg, explicit.svg);
    assert_eq!(svg.template, explicit.template);
    assert_eq!(svg.style, explicit.style);
    assert!(svg.svg.contains("<svg"));
    assert_eq!(backend.calls.get(), calls);
    assert_eq!(transport.0.get(), 0);
}

#[test]
fn typed_civil_time_discards_subseconds_but_never_hides_a_leap_second() {
    let backend = SyntheticBackend::default();
    let factory = AstrologicalSubjectFactory::new(&backend);
    let got = factory
        .birth_data("Ada", "1990-06-15T12:30:00.123456789".parse().unwrap())
        .online(false)
        .latitude(45.13)
        .longitude(10.02)
        .timezone("Europe/Rome")
        .active_points(input().active_points.unwrap())
        .build()
        .unwrap();
    assert_eq!(got, subject::create_subject(&backend, &input()).unwrap());
    let before = backend.calls.get();
    let got = factory
        .birth_data("Ada", "2016-12-31T23:59:60".parse().unwrap())
        .online(false)
        .latitude(45.13)
        .longitude(10.02)
        .timezone("Europe/Rome")
        .build()
        .unwrap_err();
    let data = BirthData {
        year: Some(2016),
        month: Some(12),
        day: Some(31),
        hour: Some(23),
        minute: Some(59),
        seconds: 60,
        ..input()
    };
    assert_eq!(got, subject::create_subject(&backend, &data).unwrap_err());
    assert_eq!(backend.calls.get(), before);
}

#[test]
fn complete_online_input_never_requires_a_lookup() {
    let backend = SyntheticBackend::default();
    let mut data = input();
    data.online = true;
    let got = AstrologicalSubjectFactory::new(&backend)
        .birth_options(data.clone())
        .build()
        .unwrap();
    let expected =
        subject::create_subject_with_transport(&backend, &data, &NoLookup(Cell::new(0))).unwrap();
    assert_eq!(got, expected);
}

#[test]
fn iso_and_current_routes_preserve_the_core_behavior() {
    let backend = SyntheticBackend::default();
    let factory = AstrologicalSubjectFactory::new(&backend);
    let timestamp = "1990-06-15T10:30:00Z";
    let got = factory
        .iso_utc_time("Ada", timestamp)
        .online(false)
        .latitude(45.13)
        .longitude(10.02)
        .timezone("Europe/Rome")
        .active_points(input().active_points.unwrap())
        .build()
        .unwrap();
    assert_eq!(
        got,
        subject::create_subject_from_iso_utc(
            &backend,
            &IsoUtcData {
                birth: input(),
                iso_utc_time: timestamp.into()
            }
        )
        .unwrap()
    );
    let now: DateTime<Utc> = timestamp.parse().unwrap();
    let got = factory
        .current_time_at("Ada", now)
        .online(false)
        .latitude(45.13)
        .longitude(10.02)
        .timezone("Europe/Rome")
        .active_points(input().active_points.unwrap())
        .build()
        .unwrap();
    assert_eq!(
        got,
        subject::create_subject_from_current_time(
            &backend,
            &CurrentData {
                birth: input(),
                now_utc: Some(now)
            }
        )
        .unwrap()
    );
    assert!(backend.calls.get() > 0);
}

#[test]
fn standalone_iso_grammar_matches_pinned_civil_fields() {
    use chrono::{Datelike, Timelike};
    let manifest: serde_json::Value = serde_json::from_str(include_str!(
        "../../validation/manifests/rust-core/iso-grammar-cases.json"
    ))
    .unwrap();
    let mut failures = Vec::new();
    for case in manifest["cases"].as_array().unwrap() {
        let input = case["input"].as_str().unwrap();
        let reading = kerykeion_core::foundation::time::parse_iso_utc_moment(input);
        if let Some(expected) = case.get("utc") {
            match reading {
                Ok(moment) => {
                    let fields = serde_json::json!([
                        moment.year(),
                        moment.month(),
                        moment.day(),
                        moment.hour(),
                        moment.minute(),
                        moment.second(),
                        moment.timestamp_subsec_micros()
                    ]);
                    if &fields != expected || moment.timestamp_subsec_nanos() % 1000 != 0 {
                        failures.push(format!(
                            "{input:?}: {fields}, nanos={} != {expected}",
                            moment.nanosecond()
                        ));
                    }
                }
                Err(error) => failures.push(format!("{input:?}: refused: {error}")),
            }
        } else {
            match reading {
                Ok(moment) => failures.push(format!("{input:?}: wrongly accepted {moment}")),
                Err(error) => {
                    assert!(matches!(
                        &error,
                        kerykeion_core::foundation::error::KerykeionError::InvalidConfiguration(_)
                    ));
                    let display = error.to_string();
                    assert!(
                        display.contains(case["input_repr"].as_str().unwrap()),
                        "{display}"
                    );
                    assert!(display.ends_with(
                        kerykeion_core::foundation::time::iso_preparation::INVALID_SUFFIX
                    ));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn standalone_iso_grammar_reaches_actual_subject_factory() {
    let backend = SyntheticBackend::default();
    let expected = subject::create_subject_from_iso_utc(
        &backend,
        &IsoUtcData {
            birth: input(),
            iso_utc_time: "1990-06-15T10:30:00Z".into(),
        },
    )
    .unwrap();
    for timestamp in [
        "19900615T103000",
        "1990-W24-5T10:30:00Z",
        "1990W245T103000,0Z",
    ] {
        let got = AstrologicalSubjectFactory::new(&backend)
            .iso_utc_options(IsoUtcData {
                birth: input(),
                iso_utc_time: timestamp.into(),
            })
            .build()
            .unwrap();
        assert_eq!(got, expected, "{timestamp}");
    }
}

#[test]
fn raw_iso_and_current_inputs_keep_every_explicit_unset_field() {
    let backend = SyntheticBackend::default();
    let factory = AstrologicalSubjectFactory::new(&backend);
    let mut birth = input();
    birth.tz_str = None;
    let iso = IsoUtcData {
        birth: birth.clone(),
        iso_utc_time: "1990-06-15T10:30:00Z".into(),
    };
    assert_eq!(
        factory.iso_utc_options(iso.clone()).build(),
        subject::create_subject_from_iso_utc(&backend, &iso)
    );
    let current = CurrentData {
        birth,
        now_utc: Some("1990-06-15T10:30:00Z".parse().unwrap()),
    };
    assert_eq!(
        factory.current_options(current.clone()).build(),
        subject::create_subject_from_current_time(&backend, &current)
    );
}

#[test]
fn civil_invalids_keep_error_precedence_and_do_not_call_backend() {
    let backend = SyntheticBackend::default();
    let factory = AstrologicalSubjectFactory::new(&backend);
    let mut cases = Vec::new();
    let mut data = input();
    data.seconds = 60;
    data.month = Some(13);
    cases.push(data);
    let mut data = input();
    data.month = Some(13);
    data.tz_str = Some("Unknown/Zone".into());
    cases.push(data);
    let mut data = input();
    data.active_points = Some(vec![]);
    cases.push(data);
    let mut data = input();
    data.lat = Some(f64::NAN);
    cases.push(data);
    let mut data = input();
    data.zodiac_type = ZodiacType::Tropical;
    data.sidereal_mode = Some(SiderealMode::Lahiri);
    cases.push(data);
    for data in cases {
        let got = factory.birth_options(data.clone()).build().unwrap_err();
        let expected = subject::create_subject(&backend, &data).unwrap_err();
        assert_eq!(got, expected);
    }
    assert_eq!(backend.calls.get(), 0);
}

#[test]
fn iso_invalids_are_not_prevalidated_by_the_factory() {
    let backend = SyntheticBackend::default();
    let factory = AstrologicalSubjectFactory::new(&backend);
    for timestamp in ["bad ISO", "1990-99-15T10:30:00Z"] {
        let got = factory
            .iso_utc_time("Ada", timestamp)
            .online(false)
            .latitude(45.13)
            .longitude(10.02)
            .timezone("Unknown/Zone")
            .build()
            .unwrap_err();
        let mut birth = input();
        birth.tz_str = Some("Unknown/Zone".into());
        let expected = subject::create_subject_from_iso_utc(
            &backend,
            &IsoUtcData {
                birth,
                iso_utc_time: timestamp.into(),
            },
        )
        .unwrap_err();
        assert_eq!(got, expected);
    }
    assert_eq!(backend.calls.get(), 0);
}

#[test]
fn iso_location_failure_precedes_timezone_resolution() {
    struct FailedLookup(Cell<usize>);
    impl GeonamesTransport for FailedLookup {
        fn search_city(&self, _: &CitySearchQuery) -> Result<serde_json::Value, TransportError> {
            self.0.set(self.0.get() + 1);
            Err(TransportError::new("owned city failure"))
        }
        fn timezone_for(&self, _: &TimezoneQuery) -> Result<serde_json::Value, TransportError> {
            panic!("city failure must stop timezone lookup")
        }
    }
    let backend = SyntheticBackend::default();
    let transport = FailedLookup(Cell::new(0));
    let mut birth = input();
    birth.online = true;
    birth.lng = None;
    birth.lat = None;
    birth.tz_str = Some("Missing/Zone".to_owned());
    birth.geonames_username = Some("fake-user".to_owned());
    let error = subject::create_subject_from_iso_utc_with_transport(
        &backend,
        &IsoUtcData {
            birth,
            iso_utc_time: "1990-06-15T10:30:00Z".to_owned(),
        },
        &transport,
    )
    .unwrap_err();
    assert_eq!(transport.0.get(), 1);
    assert_eq!(backend.calls.get(), 0);
    assert!(matches!(
        error,
        kerykeion_core::foundation::error::KerykeionError::NetworkError(_)
    ));
}

#[test]
fn advanced_typed_options_and_explicit_string_conversion_are_equivalent() {
    let backend = SyntheticBackend::default();
    let data = BirthData {
        zodiac_type: ZodiacType::Sidereal,
        sidereal_mode: Some(SiderealMode::Lahiri),
        houses_system: HouseSystem::WholeSign,
        perspective_type: Perspective::Topocentric,
        altitude: Some(123.0),
        calculate_lunar_phase: false,
        calculate_dignities: true,
        calculate_nakshatra: true,
        calculate_gauquelin: true,
        calculate_local_space: true,
        calculate_nutation: true,
        active_fixed_stars: Some(vec!["Regulus".into()]),
        ..input()
    };
    let got = AstrologicalSubjectFactory::new(&backend)
        .birth_data("Ada", local())
        .online(false)
        .latitude(45.13)
        .longitude(10.02)
        .timezone("Europe/Rome")
        .active_points(input().active_points.unwrap())
        .zodiac("Sidereal".parse().unwrap())
        .sidereal_mode(SiderealMode::parse("LAHIRI").unwrap())
        .house_system(HouseSystem::parse("W").unwrap())
        .perspective(Perspective::Topocentric)
        .altitude(123.0)
        .lunar_phase(false)
        .dignities(true)
        .nakshatra(true)
        .gauquelin(true)
        .local_space(true)
        .nutation(true)
        .active_fixed_stars(["Regulus"])
        .build()
        .unwrap();
    assert_eq!(got, subject::create_subject(&backend, &data).unwrap());
    assert!(HouseSystem::parse("not a house").is_err());
}

#[test]
fn julian_only_bce_date_is_still_reachable() {
    let backend = SyntheticBackend::default();
    let mut data = input();
    data.year = Some(-100);
    data.month = Some(2);
    data.day = Some(29);
    // Valid Julian leap day, not representable by Chrono's Gregorian date.
    assert!(chrono::NaiveDate::from_ymd_opt(-100, 2, 29).is_none());
    assert_eq!(
        AstrologicalSubjectFactory::new(&backend)
            .birth_options(data.clone())
            .build()
            .unwrap(),
        subject::create_subject(&backend, &data).unwrap()
    );
}

#[test]
fn required_failures_and_optional_diagnostics_are_not_replaced() {
    for (sun, chiron) in [(true, false), (false, true)] {
        let backend = SyntheticBackend {
            fail_sun: sun,
            fail_chiron: chiron,
            ..Default::default()
        };
        let mut data = input();
        data.active_points
            .as_mut()
            .unwrap()
            .push(AstrologicalPoint::Chiron);
        let got = AstrologicalSubjectFactory::new(&backend)
            .birth_options(data.clone())
            .build();
        assert_eq!(got, subject::create_subject(&backend, &data));
        if let Ok(subject) = got {
            assert!(!subject.ephemeris_warnings.is_empty());
        }
    }
}

#[test]
fn reusable_factory_profile_and_per_call_override_are_authoritative() {
    let (first, second) = subjects_with_points(vec![
        AstrologicalPoint::Sun,
        AstrologicalPoint::Moon,
        AstrologicalPoint::Ascendant,
        AstrologicalPoint::Venus,
        AstrologicalPoint::Mars,
    ]);
    let options = ChartDataOptions {
        include_relationship_score: false,
        include_house_comparison: false,
        ..ChartDataOptions::with_defaults()
    };
    let factory = ChartDataFactory::with_options(options.clone());
    assert_eq!(
        factory.natal(&first).unwrap(),
        chart_data::create_natal_chart_data(&first, &options).unwrap()
    );
    assert_eq!(
        factory.synastry(&first, &second).unwrap(),
        chart_data::create_synastry_chart_data(&first, &second, &options).unwrap()
    );
    let override_options = ChartDataOptions::synastry_defaults();
    let overridden = factory
        .synastry_with_options(&first, &second, &override_options)
        .unwrap();
    let ChartData::Dual(overridden) = overridden else {
        panic!("dual")
    };
    assert!(overridden.relationship_score.is_some());
    assert!(overridden.house_comparison.is_some());
    assert_eq!(
        ChartDataFactory::default().natal(&first).unwrap(),
        ChartDataFactory::new().natal(&first).unwrap()
    );
}

#[test]
fn chart_defaults_are_per_method_not_per_chart_type() {
    let (first, second) = subjects_with_points(vec![
        AstrologicalPoint::Sun,
        AstrologicalPoint::Moon,
        AstrologicalPoint::Ascendant,
        AstrologicalPoint::Venus,
        AstrologicalPoint::Mars,
    ]);
    let generic = ChartDataFactory::new()
        .chart(ChartType::Synastry, &first, Some(&second))
        .unwrap();
    let convenience = ChartDataFactory::new().synastry(&first, &second).unwrap();
    let ChartData::Dual(generic) = generic else {
        panic!("dual")
    };
    let ChartData::Dual(convenience) = convenience else {
        panic!("dual")
    };
    assert!(generic.relationship_score.is_none());
    assert!(convenience.relationship_score.is_some());
    assert!(generic.house_comparison.is_some());
    assert!(convenience.house_comparison.is_some());
    let options = ChartDataOptions {
        include_relationship_score: false,
        ..ChartDataOptions::synastry_defaults()
    };
    assert_eq!(
        ChartDataFactory::new()
            .synastry_with_options(&first, &second, &options)
            .unwrap(),
        chart_data::create_synastry_chart_data(&first, &second, &options).unwrap()
    );
}

#[test]
fn advanced_chart_options_and_dual_roles_are_preserved() {
    let (first, second) = subjects_with_points(vec![
        AstrologicalPoint::Sun,
        AstrologicalPoint::Moon,
        AstrologicalPoint::Ascendant,
        AstrologicalPoint::Venus,
        AstrologicalPoint::Mars,
    ]);
    let options = ChartDataOptions {
        active_points: Some(vec!["Sun".into(), "Moon".into()]),
        active_aspects: Some(vec![]),
        axis_orb_limit: Some(0.25),
        point_orb_adjustments: Some(Default::default()),
        distribution_method: DistributionMethod::PureCount,
        custom_weights: Some(std::collections::HashMap::from([("Sun".into(), 2.0)])),
        include_house_comparison: false,
        include_relationship_score: false,
        ..ChartDataOptions::with_defaults()
    };
    assert_eq!(
        ChartDataFactory::new()
            .natal_with_options(&first, &options)
            .unwrap(),
        chart_data::create_natal_chart_data(&first, &options).unwrap()
    );
    assert_eq!(
        ChartDataFactory::new().transit(&first, &second).unwrap(),
        chart_data::create_transit_chart_data(&first, &second, &ChartDataOptions::with_defaults())
            .unwrap()
    );
    assert_eq!(
        ChartDataFactory::new()
            .progression_with_options(&first, &second, &options)
            .unwrap(),
        chart_data::create_progression_chart_data(&first, &second, &options).unwrap()
    );
    assert_eq!(
        ChartDataFactory::new()
            .chart(ChartType::Transit, &first, None)
            .unwrap_err(),
        chart_data::create_chart_data(
            ChartType::Transit,
            &first,
            None,
            &ChartDataOptions::with_defaults()
        )
        .unwrap_err()
    );
    for data in [
        ChartDataFactory::new().synastry(&first, &second).unwrap(),
        ChartDataFactory::new().transit(&first, &second).unwrap(),
    ] {
        assert!(
            ChartDrawer::new(&data)
                .unwrap()
                .render()
                .unwrap()
                .svg
                .contains("<svg")
        );
        let ChartData::Dual(dual) = data else {
            panic!("dual")
        };
        assert_eq!(dual.first_subject, first);
        assert_eq!(dual.second_subject, second);
    }
}

#[test]
fn typed_composite_and_return_entry_points_keep_metadata() {
    let (first, second) = subjects();
    let options = ChartDataOptions::with_defaults();
    let composite = kerykeion_core::CompositeSubjectFactory::new(
        &first,
        &second,
        None,
        CompositeHouseAnchor::Auto,
    )
    .unwrap()
    .midpoint()
    .unwrap();
    assert_eq!(
        ChartDataFactory::new().composite(&composite).unwrap(),
        chart_data::create_composite_chart_data(&composite, &options).unwrap()
    );
    let returning = ReturnSubject {
        subject: second.into_base().into(),
        return_type: ReturnType::Solar,
    };
    assert_eq!(
        ChartDataFactory::new()
            .planetary_return(&first, &returning)
            .unwrap(),
        chart_data::create_return_chart_data(&first, &returning, &options).unwrap()
    );
    assert_eq!(
        ChartDataFactory::new()
            .single_wheel_return(&returning)
            .unwrap(),
        chart_data::create_single_wheel_return_chart_data(&returning, &options).unwrap()
    );
}

#[test]
fn chart_factory_progression_defaults_and_typed_per_call_options() {
    let (first, second) = subjects();
    let defaults = ChartDataOptions::with_defaults();
    let options = ChartDataOptions {
        active_points: Some(vec!["Sun".into()]),
        active_aspects: Some(vec![]),
        include_house_comparison: false,
        ..defaults.clone()
    };
    let factory = ChartDataFactory::with_options(defaults.clone());
    let composite = kerykeion_core::CompositeSubjectFactory::new(
        &first,
        &second,
        None,
        CompositeHouseAnchor::Auto,
    )
    .unwrap()
    .midpoint()
    .unwrap();
    assert_eq!(
        ChartDataFactory::new()
            .progression(&first, &second)
            .unwrap(),
        chart_data::create_progression_chart_data(&first, &second, &defaults).unwrap()
    );
    let composite_chart = factory
        .composite_with_options(&composite, &options)
        .unwrap();
    assert_eq!(
        composite_chart,
        chart_data::create_composite_chart_data(&composite, &options).unwrap()
    );
    assert_ne!(composite_chart, factory.composite(&composite).unwrap());
    let returning = ReturnSubject {
        subject: second.into_base().into(),
        return_type: ReturnType::Lunar,
    };
    let dual_return = factory
        .planetary_return_with_options(&first, &returning, &options)
        .unwrap();
    assert_eq!(
        dual_return,
        chart_data::create_return_chart_data(&first, &returning, &options).unwrap()
    );
    assert_ne!(
        dual_return,
        factory.planetary_return(&first, &returning).unwrap()
    );
    let single_return = factory
        .single_wheel_return_with_options(&returning, &options)
        .unwrap();
    assert_eq!(
        single_return,
        chart_data::create_single_wheel_return_chart_data(&returning, &options).unwrap()
    );
    assert_ne!(
        single_return,
        factory.single_wheel_return(&returning).unwrap()
    );
}

#[test]
fn drawer_default_save_and_advanced_render_share_one_renderer() {
    let (first, _) = subjects();
    let data = ChartDataFactory::new().natal(&first).unwrap();
    let drawer = ChartDrawer::new(&data).unwrap();
    // Check the no-options API signature without changing HOME or writing there.
    let _save_default: fn(&ChartDrawer<'static>) -> kerykeion_core::Result<std::path::PathBuf> =
        ChartDrawer::save_svg;
    let render = SvgRenderOptions {
        style: Some(ChartStyle::Classic),
        custom_title: Some("Rust API".into()),
        ..Default::default()
    };
    let expected = drawer.render_with_options(&render).unwrap();
    let directory = std::env::temp_dir().join(format!("kerykeion-rust-api-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let path = drawer
        .save_svg_with_options(Some(&directory), Some("api-test"), &render)
        .unwrap();
    assert_eq!(std::fs::read_to_string(path).unwrap(), expected.svg);
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn raw_stored_catalog_lookup_fields_keep_source_lowering() {
    let entries = [kerykeion_core::sky::fixed_stars::FixedStarMetadata {
        name: "CAFÉ".into(),
        slug: " A-B ".into(),
        hip_number: None,
        nomenclature: None,
        magnitude: None,
        constellation: None,
    }];
    let (slugs, names) = kerykeion_core::sky::fixed_stars::catalog_lookup_sets(&entries);
    assert!(slugs.contains(" a-b "));
    assert!(!slugs.contains("a_b"));
    assert!(names.contains("café"));
    assert!(kerykeion_core::sky::fixed_stars::is_known_star_name(
        &entries, "café"
    ));
    assert!(!kerykeion_core::sky::fixed_stars::is_known_star_name(
        &entries, "a-b"
    ));
}

#[test]
fn typed_subject_selection_uses_shared_ordered_exclusions_before_backend() {
    let backend = SyntheticBackend::default();
    let mut data = input();
    data.perspective_type = Perspective::Heliocentric;
    data.active_points = Some(vec![AstrologicalPoint::Sun]);
    let center = subject::create_subject(&backend, &data)
        .unwrap_err()
        .to_string();
    assert!(center.contains("the center body"));
    assert_eq!(backend.calls.get(), 0);
    data.active_points = Some(vec![AstrologicalPoint::Sun, AstrologicalPoint::MeanLilith]);
    let geocentric = subject::create_subject(&backend, &data)
        .unwrap_err()
        .to_string();
    assert!(geocentric.contains("geocentric-only points"));
    assert_eq!(backend.calls.get(), 0);
}

include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/support/host_iso_paths.rs"
));

#[test]
fn host_iso_typed_consumes_selected_offset_once_and_preserves_input() {
    let fixture = HostIsoPaths::new();
    let backend = SyntheticBackend::default();
    let transport = NoLookup(Cell::new(0));
    let mut birth = input();
    birth.tz_str = Some("Scope/Zone".into());
    for (instant, expected) in [
        ("2023-10-29T00:30:00Z", "2023-10-29T02:30:00+02:00"),
        ("2023-10-29T01:30:00Z", "2023-10-29T02:30:00+01:00"),
        ("2023-03-26T00:30:00Z", "2023-03-26T01:30:00+01:00"),
        ("2023-03-26T01:30:00Z", "2023-03-26T03:30:00+02:00"),
    ] {
        let data = IsoUtcData {
            birth: birth.clone(),
            iso_utc_time: instant.into(),
        };
        let before = data.birth.clone();
        let got = subject::create_subject_from_iso_utc_host_with_transport(
            &backend,
            &data,
            &transport,
            &fixture.paths,
        )
        .unwrap();
        assert_eq!(got.iso_formatted_local_datetime, expected);
        assert_eq!(got.tz_str, "Scope/Zone");
        assert_eq!(data.birth, before);
    }
    assert_eq!(transport.0.get(), 0);
    let mut reversed = fixture.paths.clone();
    reversed.directories.reverse();
    let data = IsoUtcData {
        birth,
        iso_utc_time: "2023-10-29T00:30:00Z".into(),
    };
    let got = subject::create_subject_from_iso_utc_host_with_transport(
        &backend, &data, &transport, &reversed,
    )
    .unwrap();
    assert_eq!(
        got.iso_formatted_local_datetime,
        "2023-10-29T00:30:00+00:00"
    );
    assert!(matches!(
        subject::create_subject_from_iso_utc_with_transport(&backend, &data, &transport),
        Err(kerykeion_core::KerykeionError::UnknownTimezone(_))
    ));
}

#[test]
fn host_iso_typed_preparation_errors_keep_causes_and_never_calculate() {
    use kerykeion_core::foundation::host_timezone::HostTimezoneError;
    use kerykeion_core::foundation::time::iso_local::HostPreparationError;
    use kerykeion_core::subjects::subject::HostIsoSubjectError;
    use std::error::Error;
    let fixture = HostIsoPaths::new();
    let backend = SyntheticBackend::default();
    let transport = NoLookup(Cell::new(0));
    let mut data = IsoUtcData {
        birth: input(),
        iso_utc_time: "2023-10-29T00:30:00Z".into(),
    };
    data.birth.tz_str = Some("Scope/Zone".into());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let path = fixture.paths.directories[0].join("Scope/Zone");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o0)).unwrap();
        let failed = subject::create_subject_from_iso_utc_host_with_transport(
            &backend,
            &data,
            &transport,
            &fixture.paths,
        )
        .unwrap_err();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        assert!(
            matches!(&failed, HostIsoSubjectError::Timezone(HostPreparationError::Lookup { cause: HostTimezoneError::Io { path: selected, .. }, .. }) if selected == &path)
        );
        assert!(
            failed
                .source()
                .unwrap()
                .source()
                .unwrap()
                .source()
                .is_some()
        );
    }
    std::fs::write(
        fixture.paths.directories[0].join("Scope/Zone"),
        b"bad selected TZif",
    )
    .unwrap();
    let error = subject::create_subject_from_iso_utc_host_with_transport(
        &backend,
        &data,
        &transport,
        &fixture.paths,
    )
    .unwrap_err();
    assert!(error.source().unwrap().source().is_some());
    assert!(matches!(
        error,
        HostIsoSubjectError::Timezone(HostPreparationError::Lookup {
            cause: HostTimezoneError::InvalidTzif { .. },
            ..
        })
    ));
    data.birth.tz_str = Some("../Zone".into());
    assert!(matches!(
        subject::create_subject_from_iso_utc_host_with_transport(
            &backend,
            &data,
            &transport,
            &fixture.paths
        ),
        Err(HostIsoSubjectError::Timezone(
            HostPreparationError::Lookup {
                cause: HostTimezoneError::InvalidKey(_),
                ..
            }
        ))
    ));
    let empty = kerykeion_core::foundation::host_timezone::HostTimezonePaths::from_python_tzpath(
        Some(std::ffi::OsStr::new("")),
    );
    data.birth.tz_str = Some("Europe/Rome".into());
    assert!(matches!(
        subject::create_subject_from_iso_utc_host_with_transport(
            &backend, &data, &transport, &empty
        ),
        Err(HostIsoSubjectError::Timezone(
            HostPreparationError::Lookup {
                cause: HostTimezoneError::NotFound(_),
                ..
            }
        ))
    ));
    assert_eq!(backend.calls.get(), 0);
}

#[test]
fn host_iso_typed_parse_then_location_errors_precede_zone_io() {
    let fixture = HostIsoPaths::new();
    let backend = SyntheticBackend::default();
    let mut data = IsoUtcData {
        birth: input(),
        iso_utc_time: "invalid ISO".into(),
    };
    data.birth.lng = None;
    data.birth.online = true;
    data.birth.tz_str = Some("Missing/Zone".into());
    let transport = NoLookup(Cell::new(0));
    assert!(matches!(
        subject::create_subject_from_iso_utc_host_with_transport(
            &backend,
            &data,
            &transport,
            &fixture.paths
        ),
        Err(subject::HostIsoSubjectError::Subject(
            kerykeion_core::KerykeionError::ApplicationWithCause { .. }
        ))
    ));
    assert_eq!(transport.0.get(), 0);
    data.iso_utc_time = "2023-10-29T00:30:00Z".into();
    let error = subject::create_subject_from_iso_utc_host_with_transport(
        &backend,
        &data,
        &kerykeion_core::subjects::location::SealedTransport,
        &fixture.paths,
    )
    .unwrap_err();
    assert!(matches!(
        error,
        subject::HostIsoSubjectError::Subject(kerykeion_core::KerykeionError::NetworkError(_))
    ));
    assert_eq!(backend.calls.get(), 0);
}

#[test]
fn host_iso_typed_defaults_and_lmt_keep_shared_preparation() {
    let paths =
        kerykeion_core::foundation::host_timezone::HostTimezonePaths::from_python_tzpath(None);
    let backend = SyntheticBackend::default();
    let transport = NoLookup(Cell::new(0));
    let data = IsoUtcData {
        birth: BirthData {
            name: "Default".into(),
            ..BirthData::default()
        },
        iso_utc_time: "2023-06-15T00:00:00Z".into(),
    };
    let got = subject::create_subject_from_iso_utc_host_with_transport(
        &backend, &data, &transport, &paths,
    )
    .unwrap();
    assert_eq!(got.tz_str, "Etc/GMT");
    assert_eq!(got.lng, 0.0);
    assert_eq!(got.lat, 51.5074);
    assert_eq!(
        got.iso_formatted_local_datetime,
        "2023-06-15T00:00:00+00:00"
    );
    let data = IsoUtcData {
        birth: input(),
        iso_utc_time: "1800-01-01T12:00:00Z".into(),
    };
    let got = subject::create_subject_from_iso_utc_host_with_transport(
        &backend, &data, &transport, &paths,
    )
    .unwrap();
    let instant =
        kerykeion_core::foundation::time::parse_iso_utc_moment(&data.iso_utc_time).unwrap();
    let prepared = kerykeion_core::foundation::time::iso_local::host_native(
        &data.iso_utc_time,
        "Europe/Rome",
        &instant,
        10.02,
        &paths,
    )
    .unwrap();
    assert!(
        got.iso_formatted_local_datetime
            .starts_with(&prepared.moment.format("%Y-%m-%dT%H:%M:%S").to_string())
    );
    assert!(got.iso_formatted_local_datetime.ends_with("+00:40:05"));
    assert_eq!(transport.0.get(), 0);
}

#[test]
fn host_iso_typed_backend_failure_preserves_original_subject_error() {
    let fixture = HostIsoPaths::new();
    let backend = SyntheticBackend {
        fail_sun: true,
        ..SyntheticBackend::default()
    };
    let data = IsoUtcData {
        birth: BirthData {
            tz_str: Some("Scope/Zone".into()),
            ..input()
        },
        iso_utc_time: "2023-10-29T00:30:00Z".into(),
    };
    let error = subject::create_subject_from_iso_utc_host_with_transport(
        &backend,
        &data,
        &NoLookup(Cell::new(0)),
        &fixture.paths,
    )
    .unwrap_err();
    let mut legacy = data.clone();
    legacy.birth.tz_str = Some("Europe/Rome".into());
    let expected = subject::create_subject_from_iso_utc_with_transport(
        &backend,
        &legacy,
        &NoLookup(Cell::new(0)),
    )
    .unwrap_err();
    let subject::HostIsoSubjectError::Subject(actual) = error else {
        panic!("calculation must remain a subject failure")
    };
    assert_eq!(actual, expected);
    assert!(backend.calls.get() > 0);
}

#[test]
fn host_iso_builder_configured_route_reaches_the_existing_checked_owner() {
    let fixture = HostIsoPaths::new();
    let backend = SyntheticBackend::default();
    let transport = NoLookup(Cell::new(0));
    let data = IsoUtcData {
        birth: BirthData {
            tz_str: Some("Scope/Zone".into()),
            ..input()
        },
        iso_utc_time: "2023-10-29T00:30:00Z".into(),
    };
    let factory = AstrologicalSubjectFactory::new(&backend).with_transport(&transport);
    let builder = factory
        .iso_utc_options(data.clone())
        .host_timezone_paths(fixture.paths.clone());
    assert_eq!(backend.calls.get(), 0);
    assert_eq!(transport.0.get(), 0);
    let got = builder.build_checked().unwrap();
    let expected = subject::create_subject_from_iso_utc_host_with_transport(
        &backend,
        &data,
        &transport,
        &fixture.paths,
    )
    .unwrap();
    assert_eq!(got, expected);
    let compatibility = factory
        .iso_utc_options(data.clone())
        .host_timezone_paths(fixture.paths.clone())
        .build()
        .unwrap();
    assert_eq!(compatibility, got);
    assert!(matches!(
        factory.iso_utc_options(data).build(),
        Err(kerykeion_core::KerykeionError::UnknownTimezone(_))
    ));
    assert_eq!(transport.0.get(), 0);
}

#[test]
fn host_iso_builder_defers_data_reads_and_keeps_last_options() {
    let fixture = HostIsoPaths::new();
    let backend = SyntheticBackend::default();
    let transport = NoLookup(Cell::new(0));
    let factory = AstrologicalSubjectFactory::new(&backend).with_transport(&transport);
    let builder = factory
        .iso_utc_time("First", "2023-10-29T01:30:00Z")
        .online(false)
        .timezone("Missing/Zone")
        .timezone("Scope/Zone")
        .latitude(41.9)
        .longitude(12.5)
        .seconds(99)
        .is_dst(true)
        .active_points([AstrologicalPoint::Sun, AstrologicalPoint::Moon])
        .host_timezone_paths(fixture.paths.clone());
    assert_eq!(backend.calls.get(), 0);
    assert_eq!(transport.0.get(), 0);
    // A change after collecting the paths must be read on build, not cached.
    std::fs::copy(
        fixture.paths.directories[1].join("Scope/Zone"),
        fixture.paths.directories[0].join("Scope/Zone"),
    )
    .unwrap();
    let subject = builder.build_checked().unwrap();
    assert_eq!(
        subject.iso_formatted_local_datetime,
        "2023-10-29T01:30:00+00:00"
    );
    assert_eq!(subject.name, "First");
    assert_eq!(subject.lng, 12.5);
    assert_eq!(subject.lat, 41.9);
    assert_eq!(transport.0.get(), 0);
}

#[test]
fn host_iso_builder_preserves_reader_causes_and_error_order() {
    use kerykeion_core::foundation::host_timezone::HostTimezoneError;
    use kerykeion_core::foundation::time::iso_local::HostPreparationError;
    use std::error::Error;
    let fixture = HostIsoPaths::new();
    let backend = SyntheticBackend::default();
    let transport = NoLookup(Cell::new(0));
    let factory = AstrologicalSubjectFactory::new(&backend).with_transport(&transport);
    let data = IsoUtcData {
        birth: BirthData {
            tz_str: Some("Scope/Zone".into()),
            ..input()
        },
        iso_utc_time: "2023-10-29T00:30:00Z".into(),
    };
    std::fs::write(
        fixture.paths.directories[0].join("Scope/Zone"),
        b"invalid selected TZif",
    )
    .unwrap();
    let error = factory
        .iso_utc_options(data.clone())
        .host_timezone_paths(fixture.paths.clone())
        .build_checked()
        .unwrap_err();
    assert!(matches!(
        &error,
        subject::HostIsoSubjectError::Timezone(HostPreparationError::Lookup {
            cause: HostTimezoneError::InvalidTzif { .. },
            ..
        })
    ));
    assert!(error.source().unwrap().source().is_some());
    let expected = subject::create_subject_from_iso_utc_host_with_transport(
        &backend,
        &data,
        &transport,
        &fixture.paths,
    )
    .unwrap_err()
    .into_kerykeion_error();
    assert_eq!(
        factory
            .iso_utc_options(data.clone())
            .host_timezone_paths(fixture.paths.clone())
            .build()
            .unwrap_err(),
        expected
    );
    let mut invalid = data;
    invalid.birth.online = true;
    invalid.birth.lng = None;
    invalid.iso_utc_time = "invalid ISO".into();
    assert!(matches!(
        factory
            .iso_utc_options(invalid.clone())
            .host_timezone_paths(fixture.paths.clone())
            .build_checked(),
        Err(subject::HostIsoSubjectError::Subject(
            kerykeion_core::KerykeionError::ApplicationWithCause { .. }
        ))
    ));
    assert_eq!(transport.0.get(), 0);
    invalid.iso_utc_time = "2023-10-29T00:30:00Z".into();
    let sealed = AstrologicalSubjectFactory::new(&backend);
    assert!(matches!(
        sealed
            .iso_utc_options(invalid)
            .host_timezone_paths(fixture.paths.clone())
            .build_checked(),
        Err(subject::HostIsoSubjectError::Subject(
            kerykeion_core::KerykeionError::NetworkError(_)
        ))
    ));
    assert_eq!(backend.calls.get(), 0);
}

#[test]
fn host_iso_builder_never_silently_selects_legacy_for_configured_modes() {
    use kerykeion_core::foundation::host_timezone::HostTimezoneError;
    use kerykeion_core::foundation::time::iso_local::HostPreparationError;
    let empty = kerykeion_core::foundation::host_timezone::HostTimezonePaths::from_python_tzpath(
        Some(std::ffi::OsStr::new("")),
    );
    let backend = SyntheticBackend::default();
    let transport = NoLookup(Cell::new(0));
    let factory = AstrologicalSubjectFactory::new(&backend).with_transport(&transport);
    assert!(matches!(
        factory
            .iso_utc_options(IsoUtcData {
                birth: input(),
                iso_utc_time: "2023-10-29T00:30:00Z".into()
            })
            .host_timezone_paths(empty.clone())
            .build_checked(),
        Err(subject::HostIsoSubjectError::Timezone(
            HostPreparationError::Lookup {
                key,
                cause: HostTimezoneError::NotFound(_),
            }
        )) if key == "Europe/Rome"
    ));
    assert!(matches!(
        factory
            .birth_options(input())
            .host_timezone_paths(empty.clone())
            .build(),
        Err(kerykeion_core::KerykeionError::InvalidConfiguration(message))
            if message == kerykeion_core::foundation::time::timezone_admission::diagnostic("'Europe/Rome'")
    ));
    // Complete offline location reaches the configured current reader directly;
    // missing online location would instead fail at its earlier GeoNames stage.
    assert!(matches!(
        factory
            .current_time_at("Now", "2023-06-15T00:00:00Z".parse().unwrap())
            .online(false)
            .latitude(45.13)
            .longitude(10.02)
            .timezone("Europe/Rome")
            .host_timezone_paths(empty)
            .build_checked(),
        Err(subject::HostIsoSubjectError::Timezone(
            HostPreparationError::Lookup {
                key,
                cause: HostTimezoneError::NotFound(_),
            }
        )) if key == "Europe/Rome"
    ));
    assert_eq!(backend.calls.get(), 0);
    assert_eq!(transport.0.get(), 0);
    // The checked and compatibility projections share the default dispatch.
    assert_eq!(
        factory.birth_options(input()).build_checked().unwrap(),
        factory.birth_options(input()).build().unwrap()
    );
}

#[test]
fn complete_host_civil_builder_and_factory_share_fold_gap_and_selected_paths() {
    let fixture = HostIsoPaths::new();
    let backend = SyntheticBackend::default();
    let transport = NoLookup(Cell::new(0));
    let factory = AstrologicalSubjectFactory::new(&backend).with_transport(&transport);
    for (month, day) in [(10, 29), (3, 26)] {
        for flag in [None, Some(true), Some(false)] {
            let data = BirthData {
                year: Some(2023),
                month: Some(month),
                day: Some(day),
                hour: Some(2),
                minute: Some(30),
                seconds: 17,
                is_dst: flag,
                tz_str: Some("Scope/Zone".into()),
                ..input()
            };
            let direct = subject::create_subject_from_complete_civil_host_with_transport(
                &backend,
                &data,
                &transport,
                &fixture.paths,
            );
            let builder = factory
                .birth_options(data.clone())
                .host_timezone_paths(fixture.paths.clone())
                .build_checked();
            match (direct, builder) {
                (Ok(expected), Ok(got)) => assert_eq!(got, expected),
                (Err(a), Err(b)) => {
                    assert_eq!(a.to_string(), b.to_string());
                    assert!(flag.is_none());
                }
                _ => panic!("same checked owner must preserve the wall decision"),
            }
        }
    }
    let data = BirthData {
        year: Some(2023),
        month: Some(10),
        day: Some(29),
        hour: Some(2),
        minute: Some(30),
        seconds: 17,
        is_dst: Some(true),
        tz_str: Some("Scope/Zone".into()),
        ..input()
    };
    let got = factory
        .birth_options(data.clone())
        .host_timezone_paths(fixture.paths.clone())
        .build_checked()
        .unwrap();
    assert_eq!(
        got.iso_formatted_local_datetime,
        "2023-10-29T02:30:17+02:00"
    );
    let mut reversed = fixture.paths.clone();
    reversed.directories.reverse();
    let got = factory
        .birth_options(data)
        .host_timezone_paths(reversed)
        .build_checked()
        .unwrap();
    assert_eq!(
        got.iso_formatted_local_datetime,
        "2023-10-29T02:30:17+00:00"
    );
    assert_eq!(transport.0.get(), 0);
}

#[test]
fn complete_host_civil_bce_and_supplied_offset_bypass_lookup_and_clock() {
    let paths = kerykeion_core::foundation::host_timezone::HostTimezonePaths::from_python_tzpath(
        Some(std::ffi::OsStr::new("")),
    );
    let backend = SyntheticBackend::default();
    let factory = AstrologicalSubjectFactory::new(&backend);
    let data = BirthData {
        year: Some(0),
        month: Some(2),
        day: Some(29),
        tz_str: Some("Missing/Zone".into()),
        ..input()
    };
    let got = factory
        .birth_options(data.clone())
        .host_timezone_paths(paths.clone())
        .build_checked()
        .unwrap();
    let expected = subject::PreparedSubject::from_civil_offset(&data, 0)
        .unwrap()
        .calculate(&backend)
        .result
        .unwrap();
    assert_eq!(got, expected);
    let data = BirthData {
        lmt_offset_seconds: Some(7200),
        tz_str: Some("../Ignored".into()),
        ..input()
    };
    let got = factory
        .birth_options(data.clone())
        .host_timezone_paths(paths.clone())
        .build_checked()
        .unwrap();
    let expected = subject::PreparedSubject::from_civil_offset(&data, 7200)
        .unwrap()
        .calculate(&backend)
        .result
        .unwrap();
    assert_eq!(got, expected);
    let mut incomplete = data;
    incomplete.hour = None;
    let before = backend.calls.get();
    assert!(matches!(
        factory
            .birth_options(incomplete)
            .host_timezone_paths(paths)
            .build_checked(),
        Err(subject::HostSubjectError::Subject(
            kerykeion_core::KerykeionError::InvalidConfiguration(_)
        ))
    ));
    assert_eq!(backend.calls.get(), before);
}

#[test]
fn complete_host_civil_configuration_location_points_and_calendar_precede_zone() {
    let fixture = HostIsoPaths::new();
    let backend = SyntheticBackend::default();
    let factory = AstrologicalSubjectFactory::new(&backend);
    let mut data = BirthData {
        tz_str: Some("Missing/Zone".into()),
        sidereal_mode: Some(SiderealMode::Lahiri),
        lat: Some(95.0),
        month: Some(13),
        ..input()
    };
    assert!(matches!(
        factory
            .birth_options(data.clone())
            .host_timezone_paths(fixture.paths.clone())
            .build_checked(),
        Err(subject::HostSubjectError::Subject(
            kerykeion_core::KerykeionError::InvalidConfiguration(_)
        ))
    ));
    data.sidereal_mode = None;
    assert!(matches!(
        factory
            .birth_options(data.clone())
            .host_timezone_paths(fixture.paths.clone())
            .build_checked(),
        Err(subject::HostSubjectError::Subject(
            kerykeion_core::KerykeionError::InvalidCoordinates(_)
        ))
    ));
    data.lat = Some(41.9);
    data.active_points = Some(vec![]);
    assert!(matches!(
        factory
            .birth_options(data.clone())
            .host_timezone_paths(fixture.paths.clone())
            .build_checked(),
        Err(subject::HostSubjectError::Subject(
            kerykeion_core::KerykeionError::EmptyActivePoints(_)
        ))
    ));
    data.active_points = input().active_points;
    data.month = Some(2);
    data.day = Some(30);
    assert!(matches!(
        factory
            .birth_options(data)
            .host_timezone_paths(fixture.paths.clone())
            .build_checked(),
        Err(subject::HostSubjectError::Subject(
            kerykeion_core::KerykeionError::InvalidDateTime(_)
        ))
    ));
    assert_eq!(backend.calls.get(), 0);
}

#[test]
fn complete_host_civil_lmt_named_records_boundaries_and_causes() {
    use kerykeion_core::foundation::host_timezone::{HostTimezoneError, HostTimezonePaths};
    use kerykeion_core::foundation::time::iso_local::HostPreparationError;
    use std::error::Error;
    let fixture = HostIsoPaths::new();
    let backend = SyntheticBackend::default();
    let factory = AstrologicalSubjectFactory::new(&backend);
    let mut data = BirthData {
        year: Some(1800),
        month: Some(1),
        day: Some(1),
        hour: Some(12),
        minute: Some(0),
        lng: Some(10.02),
        tz_str: Some("Scope/Zone".into()),
        ..input()
    };
    let got = factory
        .birth_options(data.clone())
        .host_timezone_paths(fixture.paths.clone())
        .build_checked()
        .unwrap();
    assert_eq!(
        got.iso_formatted_local_datetime,
        "1800-01-01T12:00:00+00:40:05"
    );
    data.year = Some(1880);
    let got = factory
        .birth_options(data.clone())
        .host_timezone_paths(fixture.paths.clone())
        .build_checked()
        .unwrap();
    assert_eq!(
        got.iso_formatted_local_datetime,
        "1880-01-01T12:00:00+00:49:56"
    );
    data.year = Some(1);
    data.hour = Some(0);
    data.minute = Some(0);
    assert!(matches!(
        factory
            .birth_options(data.clone())
            .host_timezone_paths(fixture.paths.clone())
            .build_checked(),
        Err(subject::HostSubjectError::Subject(
            kerykeion_core::KerykeionError::UnrepresentableInstant(_)
        ))
    ));
    data.year = Some(9999);
    data.month = Some(12);
    data.day = Some(31);
    data.hour = Some(23);
    data.minute = Some(59);
    data.tz_str = Some("Etc/GMT+12".into());
    assert!(matches!(
        factory
            .birth_options(data.clone())
            .host_timezone_paths(HostTimezonePaths::from_python_tzpath(None))
            .build_checked(),
        Err(subject::HostSubjectError::Subject(
            kerykeion_core::KerykeionError::UnrepresentableInstant(_)
        ))
    ));
    data.year = Some(2023);
    data.tz_str = Some("Scope/Zone".into());
    std::fs::write(
        fixture.paths.directories[0].join("Scope/Zone"),
        b"bad selected TZif",
    )
    .unwrap();
    let error = factory
        .birth_options(data)
        .host_timezone_paths(fixture.paths.clone())
        .build_checked()
        .unwrap_err();
    assert!(matches!(
        &error,
        subject::HostSubjectError::Timezone(HostPreparationError::Lookup {
            cause: HostTimezoneError::InvalidTzif { .. },
            ..
        })
    ));
    assert!(error.source().unwrap().source().is_some());
}

#[test]
fn host_current_builder_and_factory_share_transition_instants_and_path_order() {
    let fixture = HostIsoPaths::new();
    let backend = SyntheticBackend::default();
    let transport = NoLookup(Cell::new(0));
    let factory = AstrologicalSubjectFactory::new(&backend).with_transport(&transport);
    let cases = [
        ("2023-10-29T00:30:17Z", "2023-10-29T02:30:17+02:00"),
        ("2023-10-29T01:30:17Z", "2023-10-29T02:30:17+01:00"),
        ("2023-03-26T00:30:17Z", "2023-03-26T01:30:17+01:00"),
        ("2023-03-26T01:30:17Z", "2023-03-26T03:30:17+02:00"),
    ];
    for reverse in [false, true] {
        let mut paths = fixture.paths.clone();
        if reverse {
            paths.directories.reverse();
        }
        for (instant, rome) in cases {
            let mut birth = input();
            birth.tz_str = Some("Scope/Zone".into());
            // Every supplied wall field/is_dst/private offset is replaced.
            birth.year = Some(-5000);
            birth.month = Some(13);
            birth.seconds = 60;
            birth.is_dst = Some(false);
            birth.lmt_offset_seconds = Some(123);
            let data = CurrentData {
                birth,
                now_utc: Some(instant.parse().unwrap()),
            };
            let got = subject::create_subject_from_current_time_host_with_transport(
                &backend, &data, &transport, &paths,
            )
            .unwrap();
            let built = factory
                .current_options(data)
                .host_timezone_paths(paths.clone())
                .build_checked()
                .unwrap();
            assert_eq!(got, built);
            let expected = if reverse {
                instant.replace('Z', "+00:00")
            } else {
                rome.to_owned()
            };
            assert_eq!(got.iso_formatted_local_datetime, expected);
            assert_eq!(
                got.iso_formatted_utc_datetime,
                instant.replace('Z', "+00:00")
            );
        }
    }
    assert_eq!(transport.0.get(), 0);
}

#[test]
fn host_current_plain_historical_offset_and_subseconds_match_source_fields() {
    let backend = SyntheticBackend::default();
    let paths = kerykeion_core::foundation::host_timezone::HostTimezonePaths::from_python_tzpath(
        Some(std::ffi::OsStr::new("/usr/share/zoneinfo")),
    );
    for (instant, expected) in [
        ("1800-01-01T12:00:00Z", "1800-01-01T12:49:56+00:49:56"),
        ("1880-01-01T12:00:00Z", "1880-01-01T12:49:56+00:49:56"),
        (
            "2024-02-29T23:59:59.999999999Z",
            "2024-03-01T00:59:59+01:00",
        ),
    ] {
        let data = CurrentData {
            birth: input(),
            now_utc: Some(instant.parse().unwrap()),
        };
        let got = subject::create_subject_from_current_time_host_with_transport(
            &backend,
            &data,
            &NoLookup(Cell::new(0)),
            &paths,
        )
        .unwrap();
        assert_eq!(got.iso_formatted_local_datetime, expected);
        assert_eq!(got.lng, 10.02);
    }
}

#[test]
fn host_current_zone_errors_precede_birth_configuration_location_and_backend() {
    use kerykeion_core::foundation::time::iso_local::HostPreparationError;
    let fixture = HostIsoPaths::new();
    let backend = SyntheticBackend::default();
    let transport = NoLookup(Cell::new(0));
    let mut birth = input();
    birth.tz_str = Some("Missing/Zone".into());
    birth.sidereal_mode = Some(SiderealMode::Lahiri);
    birth.lat = Some(95.0);
    let mut data = CurrentData {
        birth,
        now_utc: Some("2023-10-29T00:30:00Z".parse().unwrap()),
    };
    assert!(matches!(
        subject::create_subject_from_current_time_host_with_transport(
            &backend,
            &data,
            &transport,
            &fixture.paths,
        ),
        Err(subject::HostSubjectError::Timezone(
            HostPreparationError::Lookup { .. }
        ))
    ));
    data.birth.tz_str = Some("Scope/Zone".into());
    assert!(matches!(
        subject::create_subject_from_current_time_host_with_transport(
            &backend,
            &data,
            &transport,
            &fixture.paths,
        ),
        Err(subject::HostSubjectError::Subject(
            kerykeion_core::KerykeionError::InvalidConfiguration(_)
        ))
    ));
    data.birth.sidereal_mode = None;
    assert!(matches!(
        subject::create_subject_from_current_time_host_with_transport(
            &backend,
            &data,
            &transport,
            &fixture.paths,
        ),
        Err(subject::HostSubjectError::Subject(
            kerykeion_core::KerykeionError::InvalidCoordinates(_)
        ))
    ));
    assert_eq!(backend.calls.get(), 0);
    assert_eq!(transport.0.get(), 0);
}

#[test]
fn host_current_selected_io_causes_and_no_fallback_survive_checked_builder() {
    use kerykeion_core::foundation::host_timezone::HostTimezoneError;
    use kerykeion_core::foundation::time::iso_local::HostPreparationError;
    use std::error::Error;
    let fixture = HostIsoPaths::new();
    let backend = SyntheticBackend::default();
    let transport = NoLookup(Cell::new(0));
    let factory = AstrologicalSubjectFactory::new(&backend).with_transport(&transport);
    let data = CurrentData {
        birth: BirthData {
            tz_str: Some("Scope/Zone".into()),
            ..input()
        },
        now_utc: Some("2023-10-29T00:30:00Z".parse().unwrap()),
    };
    std::fs::write(
        fixture.paths.directories[0].join("Scope/Zone"),
        b"invalid TZif",
    )
    .unwrap();
    let error = factory
        .current_options(data.clone())
        .host_timezone_paths(fixture.paths.clone())
        .build_checked()
        .unwrap_err();
    assert!(matches!(
        &error,
        subject::HostSubjectError::Timezone(HostPreparationError::Lookup {
            cause: HostTimezoneError::InvalidTzif { .. },
            ..
        })
    ));
    assert!(error.source().unwrap().source().is_some());
    let empty = kerykeion_core::foundation::host_timezone::HostTimezonePaths::from_python_tzpath(
        Some(std::ffi::OsStr::new("")),
    );
    assert!(matches!(
        factory
            .current_options(data.clone())
            .host_timezone_paths(empty)
            .build_checked(),
        Err(subject::HostSubjectError::Timezone(_))
    ));
    let mut invalid = data.clone();
    invalid.birth.tz_str = Some("../Scope/Zone".into());
    assert!(matches!(
        factory
            .current_options(invalid)
            .host_timezone_paths(fixture.paths.clone())
            .build_checked(),
        Err(subject::HostSubjectError::Timezone(
            HostPreparationError::Lookup {
                cause: HostTimezoneError::InvalidKey(_),
                ..
            }
        ))
    ));
    for online in [false, true] {
        let mut incomplete = data.clone();
        incomplete.birth.online = online;
        if !online {
            incomplete.birth.lat = None;
        }
        // An explicit key is selected before birth location validation, even
        // when coordinates are incomplete or the online flag is enabled.
        let error = factory
            .current_options(incomplete)
            .host_timezone_paths(fixture.paths.clone())
            .build_checked()
            .unwrap_err();
        assert!(matches!(
            &error,
            subject::HostSubjectError::Timezone(HostPreparationError::Lookup {
                key,
                cause: HostTimezoneError::InvalidTzif { bytes, .. },
            }) if key == "Scope/Zone"
                && bytes == b"invalid TZif"
        ));
        assert!(error.source().unwrap().source().is_some());
    }
    assert_eq!(backend.calls.get(), 0);
    assert_eq!(transport.0.get(), 0);
}

#[test]
fn host_current_conversion_boundaries_precede_birth_validation() {
    let backend = SyntheticBackend::default();
    let fixture = HostIsoPaths::new();
    for instant in ["0000-01-01T00:00:00Z", "9999-12-31T23:30:00Z"] {
        let data = CurrentData {
            birth: BirthData {
                tz_str: Some("Scope/Zone".into()),
                ..input()
            },
            now_utc: Some(instant.parse().unwrap()),
        };
        assert!(matches!(
            subject::create_subject_from_current_time_host_with_transport(
                &backend,
                &data,
                &NoLookup(Cell::new(0)),
                &fixture.paths
            ),
            Err(subject::HostSubjectError::Timezone(
                kerykeion_core::foundation::time::iso_local::HostPreparationError::Data { .. }
            ))
        ));
    }
    assert_eq!(backend.calls.get(), 0);
}

#[test]
fn current_host_preparation_is_the_constructor_stage_without_backend_or_second_lookup() {
    let backend = SyntheticBackend::default();
    let fixture = HostIsoPaths::new();
    let transport = NoLookup(Cell::new(0));
    let data = CurrentData {
        birth: BirthData {
            tz_str: Some("Scope/Zone".into()),
            ..input()
        },
        now_utc: Some("2023-10-29T01:30:17.999999999Z".parse().unwrap()),
    };
    let prepared =
        subject::prepare_complete_current_host_with_transport(&data, &transport, &fixture.paths)
            .unwrap();
    assert_eq!(backend.calls.get(), 0);
    assert_eq!(transport.0.get(), 0);
    assert_eq!(prepared.hour, Some(2));
    assert_eq!(prepared.seconds, 17);
    assert_eq!(prepared.is_dst, None);
    assert_eq!(prepared.lmt_offset_seconds, Some(3600));
    let via_stage = subject::PreparedSubject::from_civil_offset(
        &prepared,
        prepared.lmt_offset_seconds.unwrap(),
    )
    .unwrap()
    .calculate(&backend)
    .result
    .unwrap();
    let via_constructor = subject::create_subject_from_current_time_host_with_transport(
        &backend,
        &data,
        &transport,
        &fixture.paths,
    )
    .unwrap();
    assert_eq!(via_stage, via_constructor);
}

#[test]
fn prepared_subject_luminary_events_are_available_without_python() {
    use subject::preparation::LuminaryEvent;
    let prepared = subject::PreparedSubject::from_civil_offset(&input(), 0).unwrap();
    let backend = SyntheticBackend::default();
    let mut stages = Vec::new();
    let mut projector = |event: &LuminaryEvent| {
        stages.push(match event {
            LuminaryEvent::Houses(_) => "houses",
            LuminaryEvent::Begin => "begin",
            LuminaryEvent::Point(_) => "point",
            // The ordinary-model route is opt-in. This legacy constructor must
            // retain its original Houses/Begin/Sun/Moon callback stream.
            LuminaryEvent::Model(_)
            | LuminaryEvent::Sect(_)
            | LuminaryEvent::StarsBegin
            | LuminaryEvent::Star(_)
            | LuminaryEvent::StarsComplete => {
                panic!("ordinary events must not reach the legacy luminary constructor")
            }
        });
        Ok(())
    };
    let result = prepared.calculate_with_luminaries(
        &backend,
        |_| Ok(()),
        |_, value| Ok(value),
        None,
        Default::default(),
        Some(&mut projector),
    );
    assert!(result.result.is_ok());
    assert_eq!(stages, ["houses", "begin", "point", "point"]);

    // The later lunar/copy API also defaults to the legacy producer stream.
    // Adding a lunar callback alone must not opt in to ordinary model events.
    stages.clear();
    let mut projector = |event: &LuminaryEvent| {
        stages.push(match event {
            LuminaryEvent::Houses(_) => "houses",
            LuminaryEvent::Begin => "begin",
            LuminaryEvent::Point(_) => "point",
            LuminaryEvent::Model(_)
            | LuminaryEvent::Sect(_)
            | LuminaryEvent::StarsBegin
            | LuminaryEvent::Star(_)
            | LuminaryEvent::StarsComplete => {
                panic!("ordinary events must not reach the legacy lunar constructor")
            }
        });
        Ok(())
    };
    let mut lunar_calls = 0;
    let mut lunar = || {
        lunar_calls += 1;
        Ok(())
    };
    let result = prepared.calculate_with_lunar(
        &backend,
        |_| Ok(()),
        |_, value| Ok(value),
        None,
        Default::default(),
        subject::preparation::LiveSubjectHooks {
            luminaries: Some(&mut projector),
            lunar: Some(&mut lunar),
            ..Default::default()
        },
    );
    assert!(result.result.is_ok());
    assert_eq!(lunar_calls, 1);
    assert_eq!(stages, ["houses", "begin", "point", "point"]);
}

#[test]
fn mundane_shared_equal_time_order_keeps_canonical_pair_emission() {
    use kerykeion_core::{
        foundation::error::Result,
        sky::mundane_aspects::{MundaneBody, MundaneEphemeris, mundane_body, scan_mundane_aspects},
    };
    struct Equal;
    impl MundaneEphemeris for Equal {
        fn lon_speed(&self, _: f64, _: MundaneBody) -> Result<(f64, f64)> {
            Ok((0.0, 0.0))
        }
    }
    let bodies: Vec<_> = ["Moon", "Mercury", "Venus"]
        .into_iter()
        .map(|name| (name.to_owned(), mundane_body(name).unwrap()))
        .collect();
    for _ in 0..16 {
        let events = scan_mundane_aspects(
            &Equal,
            2451545.0,
            2451545.1,
            &bodies,
            &[("conjunction".into(), 0.0)],
        )
        .unwrap();
        let first: Vec<_> = events
            .iter()
            .filter(|v| v.julian_day == 2451545.0)
            .map(|v| (v.point_a.as_str(), v.point_b.as_str()))
            .collect();
        assert_eq!(
            first,
            [("Moon", "Mercury"), ("Moon", "Venus"), ("Mercury", "Venus")]
        );
    }
}

#[test]
fn mundane_shared_factory_builds_ordered_reports_and_propagates_errors() {
    use kerykeion_core::{
        foundation::error::{KerykeionError, Result},
        sky::mundane_aspects::{
            MundaneAspectFactory, MundaneBody, MundaneEphemeris, MundaneSearchOptions,
        },
    };
    struct Constant(bool);
    impl MundaneEphemeris for Constant {
        fn lon_speed(&self, _: f64, _: MundaneBody) -> Result<(f64, f64)> {
            if self.0 {
                Err(KerykeionError::InvalidConfiguration(
                    "owned synthetic failure".into(),
                ))
            } else {
                Ok((45.1234567, -0.2))
            }
        }
    }
    let model = MundaneAspectFactory::from_julian_day(
        &Constant(false),
        2451545.0,
        2451545.1,
        MundaneSearchOptions {
            points: Some(&["Venus", "Mercury", "Moon", "Moon"]),
            aspects: Some(&["conjunction", "conjunction"]),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(
        model
            .aspects
            .iter()
            .map(|v| (v.point_a.as_str(), v.point_b.as_str()))
            .collect::<Vec<_>>(),
        [("Moon", "Mercury"), ("Moon", "Venus"), ("Mercury", "Venus")]
    );
    for value in &model.aspects {
        assert_eq!(value.iso_utc, "2000-01-01T12:00:00Z");
        assert_eq!(value.point_a_longitude, 45.123457);
        assert_eq!(
            value.point_a_sign,
            kerykeion_core::foundation::enums::Sign::Tau
        );
        assert!(value.point_a_retrograde);
    }
    let error = MundaneAspectFactory::from_julian_day(
        &Constant(true),
        2451545.0,
        2451545.1,
        MundaneSearchOptions {
            points: Some(&["Moon", "Mercury"]),
            aspects: Some(&["conjunction"]),
            ..Default::default()
        },
    )
    .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("Mundane aspect search failed at JD 2451545.00000: owned synthetic failure")
    );
    let error = MundaneAspectFactory::from_julian_day(
        &Constant(true),
        0.0,
        0.0,
        MundaneSearchOptions {
            points: Some(&["Invalid"]),
            aspects: None,
            ..Default::default()
        },
    )
    .unwrap_err();
    assert!(
        error
            .to_string()
            .starts_with("Unknown points: Invalid. Valid: Moon, Mercury")
    );
    let empty = MundaneAspectFactory::from_iso_range(
        &Constant(true),
        "2000-01-01",
        "2000-01-02",
        MundaneSearchOptions {
            points: Some(&[]),
            aspects: None,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(empty.aspects.is_empty());
}

#[test]
fn occultations_shared_body_refusal_preserves_source_repr_before_provider() {
    use kerykeion_core::{
        configuration::settings::BodyId,
        foundation::error::Result,
        sky::occultations::{
            OccultationEphemeris, OccultationScanHit, OccultedBody, search_global,
        },
    };
    struct Unread;
    impl OccultationEphemeris for Unread {
        fn next_global(&self, _: f64, _: BodyId) -> Result<Option<OccultationScanHit>> {
            panic!("body refusal must precede provider acquisition")
        }
        fn next_local(
            &self,
            _: f64,
            _: BodyId,
            _: f64,
            _: f64,
        ) -> Result<Option<OccultationScanHit>> {
            panic!("body refusal must precede provider acquisition")
        }
    }
    let error =
        search_global(&Unread, 2451545.0, &OccultedBody::Name("Ve'nus".into()), 0).unwrap_err();
    assert_eq!(
        error.to_string(),
        "Unknown planet name for occultation search: \"Ve'nus\". Valid names: Ceres, Chiron, Juno, Jupiter, Mars, Mercury, Neptune, Pallas, Pholus, Pluto, Saturn, Sun, Uranus, Venus, Vesta."
    );
}

#[test]
fn occultations_shared_search_preserves_advance_site_stop_and_failures() {
    use kerykeion_core::{
        backend::OccultationKind,
        configuration::settings::BodyId,
        foundation::error::{KerykeionError, Result},
        sky::occultations::{
            OccultationEphemeris, OccultationScanHit, OccultedBody, search_global, search_local,
        },
    };
    use std::cell::RefCell;
    /// Captured Julian day, body and optional latitude/longitude degrees.
    type Call = (f64, BodyId, Option<(f64, f64)>);
    struct Script {
        calls: RefCell<Vec<Call>>,
        fail: bool,
    }
    impl Script {
        fn read(
            &self,
            jd: f64,
            body: BodyId,
            site: Option<(f64, f64)>,
        ) -> Result<Option<OccultationScanHit>> {
            self.calls.borrow_mut().push((jd, body, site));
            if self.fail {
                return Err(KerykeionError::BackendFailure("provider detail".into()));
            }
            Ok(match self.calls.borrow().len() {
                1 => Some(OccultationScanHit {
                    kind: OccultationKind::Other,
                    time_maximum_jd: 2451545.0,
                }),
                2 => Some(OccultationScanHit {
                    kind: OccultationKind::Total,
                    time_maximum_jd: 2451548.0,
                }),
                _ => None,
            })
        }
    }
    impl OccultationEphemeris for Script {
        fn next_global(&self, jd: f64, body: BodyId) -> Result<Option<OccultationScanHit>> {
            self.read(jd, body, None)
        }
        fn next_local(
            &self,
            jd: f64,
            body: BodyId,
            lat: f64,
            lng: f64,
        ) -> Result<Option<OccultationScanHit>> {
            self.read(jd, body, Some((lat, lng)))
        }
    }
    let provider = || Script {
        calls: RefCell::new(vec![]),
        fail: false,
    };
    let p = provider();
    let events = search_global(&p, 2451544.0, &OccultedBody::Name("Venus".into()), 4).unwrap();
    assert_eq!(
        events
            .iter()
            .map(|v| v.occultation_type.as_str())
            .collect::<Vec<_>>(),
        ["Unknown", "Total"]
    );
    assert_eq!(events[0].planet_name, "Venus");
    assert_eq!(events[0].datestamp, "2000-01-01T12:00:00Z");
    assert_eq!(
        *p.calls.borrow(),
        [
            (2451544.0, BodyId(3), None),
            (2451546.0, BodyId(3), None),
            (2451549.0, BodyId(3), None)
        ]
    );
    let local = provider();
    let events = search_local(&local, 2451544.0, &OccultedBody::Id(3), 41.9, 12.5, 1).unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(
        *local.calls.borrow(),
        [(2451544.0, BodyId(3), Some((41.9, 12.5)))]
    );
    let untouched = provider();
    let count = search_local(
        &untouched,
        2451544.0,
        &OccultedBody::Name("bad".into()),
        100.0,
        200.0,
        -1,
    )
    .unwrap_err();
    assert_eq!(count.to_string(), "count must be non-negative");
    let coordinate = search_local(
        &untouched,
        2451544.0,
        &OccultedBody::Name("bad".into()),
        100.0,
        200.0,
        0,
    )
    .unwrap_err();
    assert_eq!(
        coordinate.to_string(),
        "Latitude 100 is out of range; it must be between -90 and 90 degrees."
    );
    assert!(untouched.calls.borrow().is_empty());
    let failing = Script {
        calls: RefCell::new(vec![]),
        fail: true,
    };
    let error = search_global(&failing, 2451544.0, &OccultedBody::Id(3), 1).unwrap_err();
    assert_eq!(
        error.to_string(),
        "Global occultation search failed at JD 2451544.00000: Ephemeris backend failure: provider detail. This usually means the search reached a date outside the available ephemeris range; use a julian_day/count combination covered by the installed ephemeris data."
    );
}

#[test]
fn heliacal_shared_no_event_preserves_source_name_repr() {
    use kerykeion_core::{
        backend::HeliacalEventKind,
        foundation::error::Result,
        sky::heliacal::{HeliacalEphemeris, next_heliacal_rising},
    };
    struct Empty;
    impl HeliacalEphemeris for Empty {
        fn find_event(
            &self,
            _: f64,
            name: &str,
            event: HeliacalEventKind,
            site: [f64; 3],
            _: [f64; 4],
            _: [f64; 6],
        ) -> Result<Option<f64>> {
            assert_eq!(name, "Ve'nus");
            assert_eq!(event, HeliacalEventKind::Rising);
            assert_eq!(site, [12.5, 41.9, 0.0]);
            Ok(None)
        }
    }
    let error = next_heliacal_rising(
        &Empty,
        2451545.0,
        "Ve'nus",
        HeliacalObservation {
            geopos: Some(&[12.5, 41.9, 0.0]),
            ..HeliacalObservation::default()
        },
    )
    .unwrap_err();
    assert_eq!(
        error.to_string(),
        "No heliacal rising found for \"Ve'nus\" after JD 2451545.00000. If this is unexpected, verify it is a supported planet ('Mercury', 'Venus', 'Mars', 'Jupiter', 'Saturn') or a recognized fixed-star name, and try widening the search window."
    );
}

#[test]
fn heliacal_shared_search_preserves_combination_merge_and_defaults() {
    use kerykeion_core::{
        backend::HeliacalEventKind,
        foundation::error::Result,
        sky::heliacal::{DEFAULT_ATMO, DEFAULT_OBSERVER, HeliacalEphemeris, search_events},
    };
    use std::cell::RefCell;
    struct Script {
        calls: RefCell<Vec<(String, HeliacalEventKind, f64)>>,
    }
    impl HeliacalEphemeris for Script {
        fn find_event(
            &self,
            jd: f64,
            name: &str,
            event: HeliacalEventKind,
            site: [f64; 3],
            atmo: [f64; 4],
            viewer: [f64; 6],
        ) -> Result<Option<f64>> {
            assert_eq!(site, [12.5, 41.9, 0.0]);
            assert_eq!(atmo, DEFAULT_ATMO);
            assert_eq!(viewer, DEFAULT_OBSERVER);
            self.calls.borrow_mut().push((name.into(), event, jd));
            let first = if name == "Mars" { 2451547.0 } else { 2451546.0 };
            Ok(if jd <= first {
                Some(first)
            } else if jd <= first + 4.0 {
                Some(first + 4.0)
            } else {
                None
            })
        }
    }
    let p = Script {
        calls: RefCell::new(vec![]),
    };
    let events = search_events(
        &p,
        2451545.0,
        3,
        Some(&["venus", "Mars", "Venus"]),
        Some(&[1, 1, 3]),
        HeliacalObservation {
            geopos: Some(&[12.5, 41.9, 0.0]),
            ..HeliacalObservation::default()
        },
    )
    .unwrap();
    assert_eq!(
        events
            .iter()
            .map(|e| (e.planet_name.as_str(), e.event_type.as_str(), e.julian_day))
            .collect::<Vec<_>>(),
        [
            ("Venus", "heliacal_rising", 2451546.0),
            ("Venus", "evening_first", 2451546.0),
            ("Mars", "heliacal_rising", 2451547.0)
        ]
    );
    assert_eq!(events[0].datestamp, "2000-01-02");
    assert_eq!(
        *p.calls.borrow(),
        [
            ("Venus".into(), HeliacalEventKind::Rising, 2451545.0),
            ("Venus".into(), HeliacalEventKind::EveningFirst, 2451545.0),
            ("Mars".into(), HeliacalEventKind::Rising, 2451545.0),
            ("Venus".into(), HeliacalEventKind::Rising, 2451547.0),
            ("Venus".into(), HeliacalEventKind::EveningFirst, 2451547.0)
        ]
    );
    let unread = Script {
        calls: RefCell::new(vec![]),
    };
    let error = search_events(
        &unread,
        2451545.0,
        0,
        Some(&["Ve'nus"]),
        None,
        HeliacalObservation {
            geopos: Some(&[12.5, 41.9, 0.0]),
            ..HeliacalObservation::default()
        },
    )
    .unwrap_err();
    assert_eq!(
        error.to_string(),
        "Unknown planet \"Ve'nus\"; heliacal search supports ('Mercury', 'Venus', 'Mars', 'Jupiter', 'Saturn')."
    );
    assert!(unread.calls.borrow().is_empty());
}

/// The public relocation path keeps its UTC instant/points while rendering plain
/// host-zone CE fields, and refuses a local overflow after house acquisition.
#[test]
fn relocation_default_host_calendar_preserves_instant_and_checks_local_range() {
    let backend = SyntheticBackend::default();
    let mut natal = subject::PreparedSubject::from_civil_offset(&input(), 0)
        .unwrap()
        .calculate(&backend)
        .result
        .unwrap();
    natal.iso_formatted_utc_datetime = "1990-06-15T12:30:17.123456+00:00".into();
    let original = natal.clone();
    let relocated = kerykeion_core::subjects::composite::relocate_subject(
        &backend,
        &natal,
        45.0,
        10.0,
        "Owned relocation",
        None,
        Some("Etc/GMT-2"),
    )
    .unwrap();
    assert_eq!(
        relocated.iso_formatted_local_datetime,
        "1990-06-15T14:30:17.123456+02:00"
    );
    assert_eq!(
        (
            relocated.year,
            relocated.month,
            relocated.day,
            relocated.hour,
            relocated.minute
        ),
        (1990, 6, 15, 14, 30)
    );
    assert_eq!(
        relocated.iso_formatted_utc_datetime,
        natal.iso_formatted_utc_datetime
    );
    assert_eq!(relocated.julian_day, natal.julian_day);
    assert_eq!(
        relocated.sun.as_ref().unwrap().abs_pos,
        natal.sun.as_ref().unwrap().abs_pos
    );
    assert_eq!(natal, original);

    natal.year = 9999;
    natal.iso_formatted_utc_datetime = "9999-12-31T23:30:00Z".into();
    backend.calls.set(0);
    let error = kerykeion_core::subjects::composite::relocate_subject(
        &backend,
        &natal,
        45.0,
        10.0,
        "Owned relocation",
        None,
        Some("Etc/GMT-2"),
    )
    .unwrap_err();
    assert!(matches!(
        error,
        kerykeion_core::KerykeionError::ApplicationError(_)
    ));
    assert_eq!(
        error.to_string(),
        "Relocating '9999-12-31T23:30:00Z' to timezone 'Etc/GMT-2' pushes the local wall time outside the representable date range: date value out of range."
    );
    assert_eq!(backend.calls.get(), 1);

    natal.year = 1990;
    natal.iso_formatted_utc_datetime = "not-an-ISO".into();
    for zone in [None, Some("")] {
        let unchanged = kerykeion_core::subjects::composite::relocate_subject(
            &backend,
            &natal,
            45.0,
            10.0,
            "Owned relocation",
            None,
            zone,
        )
        .unwrap();
        assert_eq!(
            unchanged.iso_formatted_local_datetime,
            natal.iso_formatted_local_datetime
        );
        assert_eq!(
            (
                unchanged.year,
                unchanged.month,
                unchanged.day,
                unchanged.hour,
                unchanged.minute
            ),
            (natal.year, natal.month, natal.day, natal.hour, natal.minute)
        );
    }
    let error = kerykeion_core::subjects::composite::relocate_subject(
        &backend,
        &natal,
        45.0,
        10.0,
        "Owned relocation",
        None,
        Some("Missing/Zone"),
    )
    .unwrap_err();
    assert!(matches!(
        error,
        kerykeion_core::KerykeionError::InvalidDateTime(_)
    ));
}

/// One owned preparation lifetime spans both services and ends on late errors.
#[test]
fn relocation_preparation_releases_after_success_and_timezone_failure() {
    use kerykeion_core::backend::*;
    use std::rc::Rc;
    struct Guard(Rc<Cell<usize>>);
    impl PreparationScope for Guard {}
    impl Drop for Guard {
        fn drop(&mut self) {
            self.0.set(self.0.get() - 1);
        }
    }
    struct PreparedBackend {
        scalar: SyntheticBackend,
        active: Rc<Cell<usize>>,
    }
    impl HouseService for PreparedBackend {
        fn engine(&self) -> EngineId {
            EngineId::LibEphemeris
        }
        fn begin_preparation_scope(&self) -> Option<Box<dyn PreparationScope>> {
            self.active.set(self.active.get() + 1);
            Some(Box::new(Guard(self.active.clone())))
        }
        fn houses(&self, request: &HouseRequest) -> kerykeion_core::Result<HouseRing> {
            assert_eq!(self.active.get(), 1);
            self.scalar.houses(request)
        }
    }
    impl ObserverService for PreparedBackend {
        fn engine(&self) -> EngineId {
            EngineId::LibEphemeris
        }
        fn sun_altitude(
            &self,
            jd: f64,
            lat: f64,
            lng: f64,
            height: f64,
        ) -> kerykeion_core::Result<SunAltitude> {
            assert_eq!(self.active.get(), 1);
            self.scalar.sun_altitude(jd, lat, lng, height)
        }
        fn horizontal(
            &self,
            request: &HorizontalRequest,
        ) -> kerykeion_core::Result<HorizontalPosition> {
            self.scalar.horizontal(request)
        }
        fn gauquelin_sector(
            &self,
            request: &GauquelinSectorRequest,
        ) -> kerykeion_core::Result<f64> {
            self.scalar.gauquelin_sector(request)
        }
        fn gauquelin_ring(
            &self,
            request: &GauquelinRingRequest,
        ) -> kerykeion_core::Result<GauquelinRing> {
            self.scalar.gauquelin_ring(request)
        }
    }
    let scalar = SyntheticBackend::default();
    assert!(HouseService::begin_preparation_scope(&scalar).is_none());
    let natal = subject::PreparedSubject::from_civil_offset(&input(), 0)
        .unwrap()
        .calculate(&scalar)
        .result
        .unwrap();
    let prepared = PreparedBackend {
        scalar,
        active: Rc::new(Cell::new(0)),
    };
    for zone in ["Etc/UTC", "Missing/PreparationScope"] {
        let result = kerykeion_core::subjects::composite::relocate_subject(
            &prepared,
            &natal,
            45.0,
            10.0,
            "Prepared relocation",
            None,
            Some(zone),
        );
        assert_eq!(result.is_ok(), zone == "Etc/UTC");
        assert_eq!(prepared.active.get(), 0);
    }
}
