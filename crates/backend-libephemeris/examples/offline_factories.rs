//! Run a natal subject, solar/lunar returns and civil-day Sun events with
//! one explicitly bound offline LEB image. No downloads,
//! provider substitution or clock-dependent input is used by this example.
//!
//! Usage: `cargo run -p kerykeion-backend-libephemeris --example
//! offline_factories --locked -- [path/to/base_core.leb2]`.
//! With no argument, resolution uses `KERYKEION_LEB_FILE`, then
//! `~/.libephemeris/leb/base_core.leb2`. Missing/corrupt files or epochs
//! outside that image's coverage fail the program, never change the date or
//! engine. The JSON reports backend/data identity alongside owned results;
//! successful execution is not a claim of numerical certification.

use kerykeion_backend_libephemeris::{BACKEND_ID, LibEphemerisBackend};
use kerykeion_core::backend::{DataIdentityService, EngineId, EphemerisSource};
use kerykeion_core::sky::sun_times::SunTimesFactory;
use kerykeion_core::subjects::subject::{BirthData, create_subject};
use kerykeion_core::techniques::returns::{ReturnFactory, ReturnLocation, ReturnOptions};

/// Bind the selected image, run fixed offline factories, and emit JSON.
/// Coordinates are east/north-positive degrees; dates are Gregorian civil
/// dates in the named IANA zones. Returns use UT internally and recast at
/// whole-second precision at Rome, not at the natal London observer.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let path = args.next();
    if args.next().is_some() {
        return Err("usage: offline_factories [path/to/base_core.leb2]".into());
    }
    let backend = match path {
        Some(path) => LibEphemerisBackend::with_leb_file(path.into())?,
        None => LibEphemerisBackend::with_default_leb_file()?,
    };
    let identity = backend.data_identity();
    assert_eq!(identity.engine, EngineId::LibEphemeris);
    assert_eq!(identity.source, EphemerisSource::Leb);
    assert!(identity.source_is_requested);
    let data = BirthData {
        name: "Offline LEB natal".to_owned(),
        year: Some(1990),
        month: Some(6),
        day: Some(15),
        hour: Some(12),
        minute: Some(0),
        city: Some("London".to_owned()),
        nation: Some("GB".to_owned()),
        lng: Some(-0.12),
        lat: Some(51.5),
        tz_str: Some("Europe/London".to_owned()),
        calculate_gauquelin: true,
        calculate_local_space: true,
        ..BirthData::default()
    };
    let natal = create_subject(&backend, &data)?;
    let location = ReturnLocation::offline(
        Some(12.4964),
        Some(41.9028),
        Some("Europe/Rome"),
        Some("Rome".to_owned()),
        Some("IT".to_owned()),
        Some(50.0),
    )?;
    let returns = ReturnFactory::new(natal.clone(), location, false, ReturnOptions::default())?;
    let solar = returns.next_return_from_year(&backend, 2025, "Solar")?;
    let lunar = returns.next_return_from_year(&backend, 2025, "Lunar")?;
    let sun_times = SunTimesFactory::from_date(2023, 2, 25, 41.9, 12.5, "Europe/Rome", &backend)?;
    let output = serde_json::json!({
        "backend_id": BACKEND_ID,
        "data_path": identity.data_path,
        "requested_source": "LEB",
        "actual_source": "LEB",
        "source_is_requested": identity.source_is_requested,
        "natal": natal,
        "solar_return": solar,
        "lunar_return": lunar,
        "sun_times": sun_times,
    });
    println!("{}", serde_json::to_string_pretty(&output)?);
    Ok(())
}
