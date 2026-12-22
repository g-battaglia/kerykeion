//! Exact adapter error carriers at the pinned LibEphemeris public boundary.

use kerykeion_core::backend::session::RawHeliacalObservation;
use kerykeion_core::backend::session::RawOccultationQuery;
use std::error::Error as _;

use kerykeion_backend_libephemeris::{
    LibEphemerisBackend, RawHeliacalError, RawHelioCrossingError, RawLunarCrossingError,
    RawNodeCrossingError, RawNodesError, RawOccultationError, RawPositionError,
    RawSolarCrossingError, RawStarError, RawVisibilityError,
};
use kerykeion_core::KerykeionError;
use libephemeris_core::{
    api::{self, Target},
    constants::{
        ECL_ONE_TRY, FLG_BARYCTR, FLG_MOSEPH, FLG_SWIEPH, FLG_TOPOCTR, INTP_APOG, MARS, VENUS,
    },
    context::EphemerisContext,
    errors::Error as LebError,
    events::SearchDirection,
    native::Session,
};

#[allow(dead_code)]
mod support;
use support::native_context;

const DAY: f64 = 2_460_310.5;

#[test]
fn native_runtime_source_fields_are_available_at_both_public_paths() {
    use kerykeion_backend_libephemeris::lifecycle::{LebLifecycle, LebSourceSelection};
    use kerykeion_core::backend::diagnostics::LebCalculationMode;
    use libephemeris_core::config::ConfigurationSources;

    let sources = ConfigurationSources::load(
        [("LIBEPHEMERIS_PRECISION".into(), "medium".into())].into(),
        None,
        None,
    );
    let mut lifecycle = LebLifecycle::bound(
        LebCalculationMode::Auto,
        LebSourceSelection::NativeRuntime {
            sources,
            mode: "auto".into(),
        },
        "recorded source".into(),
    );
    for closed in [false, true] {
        if closed {
            lifecycle.close();
        }
        let kerykeion_backend_libephemeris::LebSourceSelection::NativeRuntime { sources, mode } =
            lifecycle.source()
        else {
            panic!("expected the selected native Runtime source");
        };
        assert_eq!(mode, "auto");
        assert_eq!(
            sources.environment("LIBEPHEMERIS_PRECISION"),
            Some("medium")
        );
    }
}

#[test]
fn phenomena_diagnostic_helpers_keep_sdk_text_and_the_observer_suggestion() {
    use kerykeion_backend_libephemeris::{phenomena_observer_error, phenomena_unknown_body_error};

    for body_id in [10_001, 99_999] {
        assert_eq!(
            phenomena_unknown_body_error(body_id),
            LebError::UnknownBody { body_id }.to_string()
        );
    }
    let suggestion = "FLG_TOPOCTR requires a configured observer site";
    let native = LebError::ConfigurationMissing {
        missing_config: "observer_location",
        suggestion,
    };
    assert_eq!(phenomena_observer_error(), (native.to_string(), suggestion));
}

fn matching_contexts() -> (LibEphemerisBackend, EphemerisContext) {
    let path = native_context::core_file();
    let adapter = LibEphemerisBackend::with_leb_file(path.clone()).unwrap();
    let native = native_context::bound_context([path]);
    (adapter, native)
}

fn native_cause(error: &api::Error) -> &LebError {
    error
        .source()
        .and_then(|source| source.downcast_ref::<LebError>())
        .expect("the SDK public error retains a native cause")
}

#[test]
fn sealed_phenomena_keep_the_sdk_satellite_configuration_error() {
    let (adapter, context) = matching_contexts();
    let native = context.primary_session_builder().build().unwrap();
    let io = 9_001;
    let expected = native.pheno(DAY, io, FLG_SWIEPH).unwrap_err();
    let cause = native_cause(&expected);
    assert!(
        matches!(
            cause,
            LebError::ConfigurationMissing {
                missing_config: "jpl_source_access",
                ..
            }
        ),
        "{cause:?}"
    );
    let RawPositionError::Public {
        message,
        cause: actual,
    } = adapter
        .pheno_tt_raw(DAY, io, FLG_SWIEPH, None, None)
        .unwrap_err()
    else {
        panic!("expected both public text and domain cause");
    };
    assert_eq!(message, cause.to_string());
    assert_eq!(
        actual,
        KerykeionError::BackendFailure(format!(
            "libephemeris backend: raw TT phenomena failed (jd={DAY}): {cause:?}"
        ))
    );
}

#[test]
fn raw_crossings_preserve_sdk_observer_diagnostics_in_ut_and_tt() {
    let (adapter, context) = matching_contexts();
    let native = Session::from_context(context);
    let flags = FLG_SWIEPH | FLG_TOPOCTR;
    let forward = SearchDirection::Forward;
    let target = 90.0;

    macro_rules! compare_observer {
        ($kind:ident, $sdk:expr, $raw:expr) => {{
            let expected = $sdk.unwrap_err();
            let LebError::ConfigurationMissing {
                missing_config: "observer_location",
                suggestion: expected_suggestion,
            } = &expected
            else {
                panic!("SDK did not report missing observer: {expected:?}");
            };
            let actual = $raw.unwrap_err();
            let $kind::MissingObserver {
                message,
                suggestion,
            } = actual
            else {
                panic!("adapter lost the SDK observer diagnostic: {actual:?}");
            };
            assert_eq!(message, expected.to_string());
            assert_eq!(suggestion, *expected_suggestion);
        }};
    }

    compare_observer!(
        RawSolarCrossingError,
        native.solcross_ut_direction(target, DAY, flags, forward),
        adapter.solcross_ut_raw(target, DAY, flags, false)
    );
    compare_observer!(
        RawSolarCrossingError,
        native.solcross_direction(target, DAY, flags, forward),
        adapter.solcross_tt_raw(target, DAY, flags, false)
    );
    compare_observer!(
        RawLunarCrossingError,
        native.mooncross_ut_direction(target, DAY, flags, forward),
        adapter.mooncross_ut_raw(target, DAY, flags, false)
    );
    compare_observer!(
        RawLunarCrossingError,
        native.mooncross_direction(target, DAY, flags, forward),
        adapter.mooncross_tt_raw(target, DAY, flags, false)
    );
    compare_observer!(
        RawNodeCrossingError,
        native.mooncross_node_ut_direction(DAY, flags, forward),
        adapter.mooncross_node_ut_raw(DAY, flags, false)
    );
    compare_observer!(
        RawNodeCrossingError,
        native.mooncross_node_direction(DAY, flags, forward),
        adapter.mooncross_node_tt_raw(DAY, flags, false)
    );
    compare_observer!(
        RawHelioCrossingError,
        native.helio_cross_ut(MARS, target, DAY, flags, 1),
        adapter.helio_cross_ut_raw(MARS, target, DAY, flags, false)
    );
    compare_observer!(
        RawHelioCrossingError,
        native.helio_cross(MARS, target, DAY, flags, 1),
        adapter.helio_cross_tt_raw(MARS, target, DAY, flags, false)
    );
}

#[test]
fn raw_crossings_carry_the_closed_owner_failure_in_ut_and_tt() {
    let path = native_context::core_file();
    let mut adapter = LibEphemerisBackend::with_leb_file(path.clone()).unwrap();
    adapter.close();
    let expected = KerykeionError::BackendFailure(format!(
        "libephemeris backend: sealed context needs a bound LEB image, but the backend is closed; reopen it from the preserved source selection ({})",
        path.to_string_lossy()
    ));

    macro_rules! assert_closed {
        ($kind:ident, $raw:expr) => {{
            let actual = $raw.unwrap_err();
            let $kind::Calculation(cause) = actual else {
                panic!("expected the closed owner's domain error: {actual:?}");
            };
            assert_eq!(cause, expected);
        }};
    }

    let flags = FLG_SWIEPH;
    let target = 90.0;
    assert_closed!(
        RawSolarCrossingError,
        adapter.solcross_ut_raw(target, DAY, flags, false)
    );
    assert_closed!(
        RawSolarCrossingError,
        adapter.solcross_tt_raw(target, DAY, flags, false)
    );
    assert_closed!(
        RawLunarCrossingError,
        adapter.mooncross_ut_raw(target, DAY, flags, false)
    );
    assert_closed!(
        RawLunarCrossingError,
        adapter.mooncross_tt_raw(target, DAY, flags, false)
    );
    assert_closed!(
        RawNodeCrossingError,
        adapter.mooncross_node_ut_raw(DAY, flags, false)
    );
    assert_closed!(
        RawNodeCrossingError,
        adapter.mooncross_node_tt_raw(DAY, flags, false)
    );
    assert_closed!(
        RawHelioCrossingError,
        adapter.helio_cross_ut_raw(MARS, target, DAY, flags, false)
    );
    assert_closed!(
        RawHelioCrossingError,
        adapter.helio_cross_tt_raw(MARS, target, DAY, flags, false)
    );
}

#[test]
fn raw_tt_position_keeps_the_sdk_barycentric_moshier_rejection() {
    let (adapter, context) = matching_contexts();
    let native = context.primary_session_builder().build().unwrap();
    let flags = FLG_BARYCTR | FLG_MOSEPH;
    let expected = native.calc(DAY, MARS, flags).unwrap_err();
    let cause = native_cause(&expected);
    assert!(matches!(
        cause,
        LebError::UnsupportedFlagCombination { entry: "calc", flags: returned }
            if *returned == flags
    ));

    let actual = adapter.calc_tt_raw(DAY, MARS, flags).unwrap_err();
    let RawPositionError::Calculation(error) = actual else {
        panic!("expected the SDK's flag failure to reach the raw position carrier: {actual:?}");
    };
    let operation = "raw TT position";
    assert_eq!(
        error,
        KerykeionError::UnsupportedCapability {
            operation: operation.to_owned(),
            reason: format!("libephemeris backend: {operation} failed (jd={DAY}): {cause:?}"),
        }
    );
}

/// The maximum solver can reject a different number than the input day.
#[test]
fn solar_maximum_keeps_the_solver_value_and_raw_operation_separate() {
    let (adapter, context) = matching_contexts();
    let native = Session::from_context(context);
    let site = Some((-96.8, 32.7, 1250.0));
    let day = f64::INFINITY;
    let expected = native
        .sol_eclipse_max_time(day, Some([-96.8, 32.7, 1250.0]), 0.125)
        .unwrap_err();
    assert!(matches!(expected, LebError::NonFiniteArgument { value } if value.is_nan()));
    assert_eq!(
        adapter
            .sol_eclipse_max_time_raw(day, site, 0.125)
            .unwrap_err(),
        KerykeionError::InvalidConfiguration(format!(
            "libephemeris backend: raw solar maximum failed (jd={day}): {expected:?}"
        ))
    );
    assert_eq!(
        adapter
            .facade_sol_eclipse_max_time(day, site, 0.125)
            .unwrap_err(),
        KerykeionError::value_error(expected.to_string())
    );
}

#[test]
fn raw_occultation_geography_keeps_the_sdk_nonfinite_epoch_failure() {
    let (adapter, context) = matching_contexts();
    let native = context.primary_session_builder().build().unwrap();
    let day = f64::NAN;
    let expected = native
        .lun_occult_where(day, &Target::Body(VENUS), FLG_SWIEPH)
        .unwrap_err();
    let cause = native_cause(&expected);
    assert!(
        matches!(cause, LebError::NonFiniteArgument { value } if value.to_bits() == day.to_bits())
    );

    let actual = adapter
        .lun_occult_where_raw(day, VENUS, None, FLG_SWIEPH)
        .unwrap_err();
    let RawOccultationError::Calculation(error) = actual else {
        panic!("expected the SDK's nonfinite epoch in the calculation carrier: {actual:?}");
    };
    assert_eq!(
        error,
        KerykeionError::InvalidConfiguration(format!(
            "libephemeris backend: raw occultation geography failed (jd={day}): {cause:?}"
        ))
    );
}

/// A topocentric geography request preserves the SDK's observer diagnostic.
#[test]
fn occultation_geography_keeps_the_native_observer_requirement() {
    let (adapter, context) = matching_contexts();
    let native = context.primary_session_builder().build().unwrap();
    let flags = FLG_SWIEPH | FLG_TOPOCTR;
    let error = native
        .lun_occult_where(DAY, &Target::Body(VENUS), flags)
        .unwrap_err();
    let cause = native_cause(&error).primary_error();
    let LebError::ConfigurationMissing {
        missing_config: "observer_location",
        suggestion: expected,
    } = cause
    else {
        panic!("expected a missing observer: {cause:?}");
    };
    let actual = adapter
        .lun_occult_where_raw(DAY, VENUS, None, flags)
        .unwrap_err();
    let RawOccultationError::MissingObserver {
        message,
        suggestion,
    } = actual
    else {
        panic!("expected the native observer diagnostic: {actual:?}");
    };
    assert_eq!(message, cause.to_string());
    assert_eq!(suggestion, *expected);
}

/// Invalid flag combinations retain the producer's operation and rejected bits.
#[test]
fn raw_occultations_keep_native_flag_diagnostics() {
    let (adapter, context) = matching_contexts();
    let native = context.primary_session_builder().build().unwrap();
    let flags = 100_002;
    let site = [12.5, 41.9, 0.0];
    let target = Target::Body(VENUS);
    let geography = native.lun_occult_where(2_460_409.26, &target, flags);
    let local = native.lun_occult_when_loc(DAY, &target, site, flags, ECL_ONE_TRY);
    let query = RawOccultationQuery {
        julian_day: DAY,
        body: VENUS,
        star_name: None,
        flags,
        backward: false,
        one_try: true,
    };
    for (expected, actual) in [
        (
            geography.unwrap_err(),
            adapter
                .lun_occult_where_raw(2_460_409.26, VENUS, None, flags)
                .unwrap_err(),
        ),
        (
            local.unwrap_err(),
            adapter
                .lun_occult_when_loc_raw(query, site.into())
                .unwrap_err(),
        ),
    ] {
        let cause = native_cause(&expected).primary_error();
        assert!(matches!(cause, LebError::UnsupportedFlagCombination { .. }));
        let RawOccultationError::Search(detail) = actual else {
            panic!("expected the native flag diagnostic: {actual:?}");
        };
        assert_eq!(detail, cause.to_string());
    }
}

#[test]
fn raw_global_occultation_keeps_the_requested_uncurated_body() {
    let (adapter, context) = matching_contexts();
    let native = context.primary_session_builder().build().unwrap();
    // The installed Python global-occultation test already requires refusal of
    // this same sealed Base request. Inspect the Rust carrier's integer as well.
    let body = 99_999;
    let expected = native
        .lun_occult_when_glob(DAY, &Target::Body(body), FLG_SWIEPH, 0, ECL_ONE_TRY)
        .unwrap_err();
    assert!(matches!(
        native_cause(&expected),
        LebError::LebBodyNotFound { .. } | LebError::UnknownBody { .. }
    ));

    let actual = adapter
        .lun_occult_when_glob_raw(
            RawOccultationQuery {
                julian_day: DAY,
                body,
                star_name: None,
                flags: FLG_SWIEPH,
                backward: false,
                one_try: true,
            },
            0,
        )
        .unwrap_err();
    let RawOccultationError::UncuratedAsteroid(actual_body) = actual else {
        panic!("expected the SDK's uncurated body refusal: {actual:?}");
    };
    assert_eq!(actual_body, body);
}

/// Both node clocks preserve the native refusal; the domain service keeps its original kind.
#[test]
fn raw_nodes_preserve_unknown_and_unsupported_targets() {
    use kerykeion_backend_libephemeris::PositionBodyError;
    use kerykeion_core::backend::session::configuration::PositionConfiguration;

    let (mut adapter, context) = matching_contexts();
    let native = context.primary_session_builder().build().unwrap();
    let configuration = PositionConfiguration {
        flags: None,
        zodiac: None,
        perspective: None,
        sidereal: None,
        observer: None,
    };
    for body in [10, 999_999] {
        let expected = native.nod_aps_ut(DAY, body, 1, FLG_SWIEPH).unwrap_err();
        let cause = native_cause(&expected);
        let domain = adapter
            .nod_aps_ut_raw(DAY, body, 1, FLG_SWIEPH, None, None)
            .unwrap_err();
        for error in [
            adapter
                .facade_nod_aps_ut_observed(DAY, body, 1, FLG_SWIEPH, &configuration)
                .unwrap_err(),
            adapter
                .facade_nod_aps_tt(DAY, body, 1, FLG_SWIEPH, &configuration)
                .unwrap_err(),
        ] {
            match (cause, error) {
                (
                    LebError::InvalidOrbitalObject { entry, detail },
                    RawNodesError::Object {
                        entry: name,
                        detail: text,
                    },
                ) => {
                    assert_eq!((*entry, detail), (name, &text));
                    assert!(matches!(domain, KerykeionError::BackendFailure(_)));
                }
                (
                    LebError::UnknownBody { body_id },
                    RawNodesError::Body(PositionBodyError::Unknown {
                        body_id: id,
                        message,
                        ..
                    }),
                ) => {
                    assert_eq!(*body_id, id);
                    assert_eq!(message, cause.to_string());
                    assert!(matches!(
                        domain,
                        KerykeionError::UnsupportedCapability { .. }
                    ));
                }
                other => panic!("unexpected node diagnostics: {other:?}"),
            }
        }
    }
}

#[test]
fn raw_tt_nodes_keep_the_sdk_missing_observer_error() {
    let (adapter, context) = matching_contexts();
    let native = context.primary_session_builder().build().unwrap();
    let flags = FLG_SWIEPH | FLG_TOPOCTR;
    let expected = native.nod_aps(DAY, INTP_APOG, 0, flags).unwrap_err();
    let cause = native_cause(&expected);
    assert!(matches!(
        cause,
        LebError::ConfigurationMissing {
            missing_config: "observer_location",
            ..
        }
    ));

    let actual = adapter
        .nod_aps_tt_raw(DAY, INTP_APOG, 0, flags, None, None)
        .unwrap_err();
    let RawNodesError::Calculation(error) = actual else {
        panic!("expected the SDK observer diagnostic in the calculation carrier: {actual:?}");
    };
    assert_eq!(
        error,
        KerykeionError::BackendFailure(format!(
            "libephemeris backend: raw TT nodes/apsides failed (jd={DAY}): {cause:?}"
        ))
    );
}

#[test]
fn raw_heliacal_and_visibility_keep_closed_owner_errors() {
    let path = native_context::core_file();
    let mut adapter = LibEphemerisBackend::with_leb_file(path.clone()).unwrap();
    adapter.close();
    let expected = KerykeionError::BackendFailure(format!(
        "libephemeris backend: sealed context needs a bound LEB image, but the backend is closed; reopen it from the preserved source selection ({})",
        path.to_string_lossy()
    ));
    let site = [12.5, 41.9, 0.0];
    let atmosphere = [1013.25, 15.0, 40.0, 0.0];
    let viewer = [36.0, 1.0, 0.0, 0.0, 0.0, 0.0];
    let heliacal = adapter
        .heliacal_pheno_ut_raw(
            DAY,
            "Venus",
            VENUS,
            1,
            RawHeliacalObservation {
                geopos: site,
                atmosphere,
                viewer: &viewer,
            },
            FLG_SWIEPH,
        )
        .unwrap_err();
    assert!(
        matches!(
            &heliacal,
            RawHeliacalError::Calculation(error) if *error == expected
        ),
        "{heliacal:?}"
    );
    let visibility = adapter
        .vis_limit_mag_raw(
            DAY,
            "Venus",
            Some(VENUS),
            RawHeliacalObservation {
                geopos: site,
                atmosphere,
                viewer: &viewer,
            },
            FLG_SWIEPH,
        )
        .unwrap_err();
    assert!(
        matches!(
            &visibility,
            RawVisibilityError::Star(RawStarError::Calculation(error)) if *error == expected
        ),
        "{visibility:?}"
    );
}
