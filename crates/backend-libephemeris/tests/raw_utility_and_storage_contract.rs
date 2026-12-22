//! Compare reference-free utilities and typed file admission with the pinned SDK.

use kerykeion_backend_libephemeris::{
    LebFileLoadError, LibEphemerisBackend, heliacal_object_number,
};
use kerykeion_core::KerykeionError;
use kerykeion_core::backend::diagnostics::LebInventoryService;
use libephemeris_core::{constants, leb::LebFile, stars, time};
use std::{error::Error, io::ErrorKind, path::PathBuf};

mod support;
pub use support::native_context;

#[test]
fn typed_timezone_matches_native_clock_and_gregorian_day_shift() {
    let cases = [
        (2000, 13, -1, 12, 0, -0.0, 0.0),
        (2000, 1, 1, 0, 0, 0.125, 1.0),
        (1999, 12, 31, 23, 59, 59.5, -1.0),
        (2016, 12, 31, 23, 59, 60.0, 0.0),
        (2024, 2, 29, 10, 0, 0.5, 1.0 / 3600.0),
        (-50, 1, 1, 0, 0, 0.5, 1.0),
    ];
    for (year, month, day, hour, minute, second, offset) in cases {
        let actual =
            LibEphemerisBackend::utc_time_zone_raw(year, month, day, hour, minute, second, offset)
                .unwrap();
        let native = time::utc_time_zone(year, month, day, hour, minute, second, offset).unwrap();
        assert_eq!(
            (
                actual.0,
                actual.1,
                actual.2,
                actual.3,
                actual.4,
                actual.5.to_bits()
            ),
            (
                native.year,
                native.month,
                native.day,
                native.hour,
                native.minute,
                native.second.to_bits()
            )
        );
    }
    for (second, offset) in [(f64::NAN, 1.0), (0.0, f64::INFINITY)] {
        assert!(time::utc_time_zone(2000, 1, 1, 0, 0, second, offset).is_err());
        assert_eq!(
            LibEphemerisBackend::utc_time_zone_raw(2000, 1, 1, 0, 0, second, offset),
            Err(KerykeionError::InvalidConfiguration(
                "UTC timezone clock fields must be finite".into()
            ))
        );
    }
}

#[test]
fn fixed_star_id_names_preserve_complete_native_order() {
    let native = stars::list_fixed_stars();
    let actual = LibEphemerisBackend::fixed_star_id_names();
    assert!(!native.is_empty());
    assert_eq!(actual.len(), native.len());
    for ((id, name), native) in actual.iter().zip(native) {
        assert_eq!((*id, name.as_str()), (native.id(), native.name()));
    }
}

#[test]
fn heliacal_name_lookup_admits_planet_ids_and_preserves_refusals() {
    assert_eq!(
        heliacal_object_number("  moon\t").unwrap(),
        Some(constants::MOON)
    );
    assert_eq!(
        heliacal_object_number("\u{001c}VenUs").unwrap(),
        Some(constants::VENUS)
    );
    for name in ["Sun", "0", "a definitely absent heliacal name"] {
        assert_eq!(heliacal_object_number(name).unwrap(), None);
    }
}

#[test]
fn explicit_automatic_file_preserves_the_selected_native_and_io_failures() {
    let project = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let missing = project.join("absent-automatic-leb-typed-error.leb2");
    let direct_missing = std::fs::read(&missing).unwrap_err();
    let Err(rejected) = LibEphemerisBackend::with_automatic_leb_file(missing.clone()) else {
        panic!("the selected file does not exist");
    };
    let LebFileLoadError::Io { path, error } = &rejected else {
        panic!("unexpected admission error {rejected:?}");
    };
    assert_eq!(*path, missing);
    assert_eq!(error.kind(), ErrorKind::NotFound);
    assert_eq!(error.raw_os_error(), direct_missing.raw_os_error());
    assert!(std::ptr::eq(
        rejected
            .source()
            .unwrap()
            .downcast_ref::<std::io::Error>()
            .unwrap(),
        error,
    ));

    let corrupt = project.join("Cargo.toml");
    let bytes = std::fs::read(&corrupt).unwrap();
    let label = corrupt.to_string_lossy().into_owned();
    let native = LebFile::from_bytes(label.clone(), bytes)
        .expect_err("the test manifest is not a LEB container");
    let Err(rejected) = LibEphemerisBackend::with_automatic_leb_file(corrupt) else {
        panic!("the selected file contains the manifest");
    };
    let LebFileLoadError::Native(cause) = rejected else {
        panic!("a decode failure must use the native classification");
    };
    assert_eq!(
        cause,
        KerykeionError::BackendFailure(format!("cannot decode {label}: {native:?}"))
    );
}

/// Compare the automatic owner with the SDK bound to the same single image.
#[test]
fn explicit_automatic_file_uses_only_the_selected_image() {
    let path = native_context::core_file();
    let owner = LibEphemerisBackend::with_automatic_leb_file(path.clone()).unwrap();
    let inventory = owner.leb_inventory().unwrap();
    assert!(inventory.is_ready());
    assert_eq!(inventory.files, [path.to_string_lossy().into_owned()]);

    let context = native_context::bound_context([path]);
    let native = context.primary_session_builder().build().unwrap();
    let flags = constants::FLG_SWIEPH | constants::FLG_SPEED;
    for body in [constants::SUN, constants::MARS] {
        let expected = native.calc_ut(2451545.0, body, flags).unwrap();
        let (words, returned_flags) = owner.calc_ut_raw(2451545.0, body, flags).unwrap();
        assert_eq!(words.map(f64::to_bits), expected.values.map(f64::to_bits));
        assert_eq!(returned_flags, expected.returned_flags);
    }
}
