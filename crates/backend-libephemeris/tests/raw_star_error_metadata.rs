//! Native stellar errors retain catalog metadata or the failed observing sample.
//!
//! Explicit image admission supplies the same context to both owners. No
//! successful astronomical vectors are stored.

use kerykeion_backend_libephemeris::{LibEphemerisBackend, RawStarError};
use libephemeris_core::errors::Error;
use libephemeris_core::native::Session;
use libephemeris_core::stars::{fixstar_mag, fixstar2_mag, resolve_star_ref, resolve_star2};

mod support;
pub use support::native_context;

const V1_MISSES: [&str; 5] = [
    "",
    "not-a-real-native-star",
    "Sirius%",
    ",not-a-real-native-star",
    "999999",
];
const V2_MISSES: [&str; 6] = [
    "",
    "not-a-real-native-star",
    "Siri",
    ",not-a-real-native-star",
    "999999",
    "unknown%",
];

fn same_catalog_failure<T, U>(
    query: &str,
    actual: Result<T, RawStarError>,
    expected: Result<U, Error>,
) {
    let (
        Err(RawStarError::NotFound {
            message,
            search_type,
        }),
        Err(expected @ Error::StarNotFound { .. }),
    ) = (actual, expected)
    else {
        panic!("unresolved query must retain both native catalog failure variants");
    };
    let Error::StarNotFound {
        star_id,
        search_type: Some(native_search_type),
    } = &expected
    else {
        panic!("native catalog failure must retain its original query and search form");
    };
    assert!(star_id == query, "native error changed the original query");
    assert!(
        search_type == *native_search_type,
        "native catalog search form differs"
    );
    assert!(
        message == expected.to_string(),
        "native public catalog display differs"
    );
}

#[test]
fn catalog_query_and_magnitude_failures_keep_native_error_metadata() {
    for query in V1_MISSES {
        let native = resolve_star_ref(query).map_err(|error| match error {
            libephemeris_core::stars::StarResolveError::Miss(failure) => failure.to_error(query),
            libephemeris_core::stars::StarResolveError::Refused(error) => error,
        });
        same_catalog_failure(
            query,
            LibEphemerisBackend::fixed_star_query_v1(query),
            native,
        );
        same_catalog_failure(
            query,
            LibEphemerisBackend::fixed_star_magnitude_v1(query),
            fixstar_mag(query),
        );
    }
    for query in V2_MISSES {
        let native = resolve_star2(query).map_err(|error| match error {
            libephemeris_core::stars::StarResolveError::Miss(failure) => failure.to_error(query),
            libephemeris_core::stars::StarResolveError::Refused(error) => error,
        });
        // Both independent native metadata entries must retain the same public
        // error; the adapter magnitude entry is compared with each authority.
        same_catalog_failure(
            query,
            LibEphemerisBackend::fixed_star_magnitude_v2(query),
            native,
        );
        same_catalog_failure(
            query,
            LibEphemerisBackend::fixed_star_magnitude_v2(query),
            fixstar2_mag(query),
        );
    }
}

/// The raw missing-name option must not suppress a failed Earth observation.
#[test]
fn raw_batch_skip_missing_preserves_the_native_range_verdict() {
    use kerykeion_core::backend::diagnostics::CoverageService;

    let path = native_context::core_file();
    let backend = LibEphemerisBackend::with_leb_file(path.clone()).unwrap();
    let session = Session::from_context(native_context::bound_context([path]));
    let window = backend.body_coverage(14, 2_451_545.0).unwrap();
    let day = window.jd_start - 1.0;
    let names = ["Spica", "Regulus"];
    let expected = session
        .batch_fixstars_ut(&names, day, 258, false)
        .unwrap_err();
    let Error::LebOutOfRange {
        body_id,
        jd,
        start,
        end,
    } = expected.primary_error()
    else {
        panic!("expected a stored range error, got {expected:?}");
    };
    for skip_missing in [false, true] {
        let error = backend
            .batch_fixstars_ut_raw_fast(&names, day, 258, skip_missing)
            .unwrap_err();
        let RawStarError::Range(range) = error else {
            panic!("native range error lost: {error:?}");
        };
        assert_eq!(range.body_id, Some(*body_id));
        assert_eq!(range.requested_jd.to_bits(), jd.to_bits());
        assert_eq!((range.start_jd, range.end_jd), (*start, *end));
        assert_eq!(range.to_string(), expected.primary_error().to_string());
    }
}

/// Lookup refusal precedes observation and publishes no trace.
#[test]
fn four_raw_position_entries_keep_native_lookup_errors_without_trace_records() {
    let path = native_context::core_file();
    let backend = LibEphemerisBackend::with_leb_file(path.clone()).unwrap();
    let session = Session::from_context(native_context::bound_context([path]));
    let token = backend.start_tracing();
    let before = backend.trace_snapshot();
    for entry in 0..4 {
        let misses: &[&str] = if entry >= 2 { &V2_MISSES } else { &V1_MISSES };
        for query in misses {
            let actual = match entry {
                0 => backend.fixstar_ut_raw(query, 2_451_545.0, 2),
                1 => backend.fixstar_raw(query, 2_451_545.0, 2),
                2 => backend.fixstar2_ut_raw(query, 2_451_545.0, 2),
                _ => backend.fixstar2_raw(query, 2_451_545.0, 2),
            };
            let native = match entry {
                0 => session.fixstar_ut(query, 2_451_545.0, 2),
                1 => session.fixstar(query, 2_451_545.0, 2),
                2 => session.fixstar2_ut(query, 2_451_545.0, 2),
                _ => session.fixstar2(query, 2_451_545.0, 2),
            };
            same_catalog_failure(query, actual, native);
            assert!(
                backend.trace_snapshot() == before,
                "failed lookup published a trace record"
            );
        }
    }
    assert!(
        backend.reset_tracing(token),
        "native trace owner was not retained"
    );
}
