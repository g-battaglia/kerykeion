//! Global lunar searches preserve the public native Session request and result.

use kerykeion_backend_libephemeris::{LibEphemerisBackend, RawEclipseError};
use kerykeion_core::foundation::error::KerykeionError;
use libephemeris_core::constants::{ECL_ANNULAR, FLG_NOGDEFL, FLG_SIDEREAL, FLG_SPEED, FLG_SWIEPH};
use libephemeris_core::errors::Error as NativeError;
use libephemeris_core::native::Session;
use libephemeris_core::time::{Calendar, julday};

mod support;
pub use support::native_context;

#[test]
fn raw_global_lunar_keeps_native_status_and_all_contact_bits() {
    let image = native_context::core_file();
    let backend = LibEphemerisBackend::with_leb_file(image.clone())
        .unwrap_or_else(|_| panic!("the admitted test image must bind"));
    let native = Session::from_context(native_context::bound_context([image]));
    let start = julday(2026, 1, 1, 0.0, Calendar::Gregorian)
        .unwrap_or_else(|_| panic!("the declared Gregorian seed must be valid"));
    let requests = [
        (start, FLG_SWIEPH, 0, false),
        (2_451_545.0, FLG_SWIEPH, 0, false),
        (start, FLG_SWIEPH, 0, true),
        (start, FLG_SWIEPH | FLG_SPEED, 0, false),
        (start, FLG_SWIEPH | FLG_NOGDEFL, 0, false),
    ];
    for (case, (day, flags, mask, backward)) in requests.into_iter().enumerate() {
        let expected = native
            .lun_eclipse_when(day, flags, mask, backward)
            .unwrap_or_else(|_| panic!("native lunar request {case} must be served"));
        let actual = backend
            .lun_eclipse_when_raw(day, flags, mask, backward)
            .unwrap_or_else(|_| panic!("raw lunar request {case} must be served"));
        assert!(
            actual.0 == expected.0,
            "native lunar status differs for request {case}"
        );
        assert!(
            actual
                .1
                .iter()
                .zip(&expected.1)
                .all(|(actual, expected)| actual.to_bits() == expected.to_bits()),
            "native lunar contact bits differ for request {case}"
        );
    }
}

#[test]
fn raw_global_lunar_keeps_native_filter_and_frame_error_order() {
    let image = native_context::core_file();
    let backend = LibEphemerisBackend::with_leb_file(image.clone())
        .unwrap_or_else(|_| panic!("the admitted test image must bind"));
    let native = Session::from_context(native_context::bound_context([image]));
    let day = julday(2026, 1, 1, 0.0, Calendar::Gregorian)
        .unwrap_or_else(|_| panic!("the declared Gregorian seed must be valid"));

    for flags in [FLG_SWIEPH, FLG_SWIEPH | FLG_SIDEREAL] {
        let expected = native
            .lun_eclipse_when(day, flags, ECL_ANNULAR, false)
            .err()
            .unwrap_or_else(|| panic!("the native lunar request must refuse"));
        if flags == FLG_SWIEPH {
            assert!(
                matches!(&expected, NativeError::InvalidEclipseSearch { .. }),
                "the native filter must reject an annular-only lunar request"
            );
        } else {
            // The public Session constructs its admitted frame before the
            // lunar filter: an unsupported frame wins over an invalid mask.
            assert!(
                matches!(&expected, NativeError::UnsupportedFlagCombination { .. }),
                "the native frame refusal must precede the lunar filter"
            );
        }
        let actual = backend
            .lun_eclipse_when_raw(day, flags, ECL_ANNULAR, false)
            .err()
            .unwrap_or_else(|| panic!("the raw lunar request must retain native refusal"));
        match (expected, actual) {
            (NativeError::InvalidEclipseSearch { detail, .. }, RawEclipseError::Search(actual)) => {
                assert!(actual == detail, "the native lunar filter detail changed");
            }
            (
                expected @ NativeError::UnsupportedFlagCombination { .. },
                RawEclipseError::Calculation(KerykeionError::UnsupportedCapability {
                    reason, ..
                }),
            ) => {
                assert!(
                    reason.contains(&format!("{expected:?}")),
                    "the complete native frame refusal changed"
                );
            }
            _ => panic!("the raw lunar error taxonomy differs from the native operation"),
        }
    }
}
