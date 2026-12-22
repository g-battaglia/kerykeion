//! Run real lunar-occultation and heliacal consumers over a bound LEB image.
//!
//! `cargo run -p kerykeion-backend-libephemeris --release --example
//! offline_events --locked -- [path/to/base_core.leb2]`.
//! Release mode avoids the high debug overhead of the full visibility raster;
//! it does not change flags, cadence, precision or error policy. No data
//! downloads, alternative providers or implicit clock/online location inputs.

use kerykeion_backend_libephemeris::{BACKEND_ID, LibEphemerisBackend};
use kerykeion_core::backend::DataIdentityService;
use kerykeion_core::sky::eclipses::january_first_jd;
use kerykeion_core::sky::heliacal::HeliacalObservation;
use kerykeion_core::sky::heliacal::{BackendHeliacal, next_heliacal_rising};
use kerykeion_core::sky::occultations::{
    BackendOccultations, OccultedBody, search_global, search_local,
};

/// Bind real data, run fixed 2023 requests and emit identity/owned models.
/// Occultations use a sea-level San Antonio observer (north/east-positive
/// degrees); first visibility uses Rome at 50 m, source default atmosphere/
/// physiology with flags 0. All searches start from a Gregorian UT Julian Day.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let path = args.next();
    if args.next().is_some() {
        return Err("usage: offline_events [path/to/base_core.leb2]".into());
    }
    let backend = match path {
        Some(path) => LibEphemerisBackend::with_leb_file(path.into())?,
        None => LibEphemerisBackend::with_default_leb_file()?,
    };
    let start = january_first_jd(2023);
    let occultations = BackendOccultations::new(&backend);
    let target = OccultedBody::from("Venus");
    let global = search_global(&occultations, start, &target, 1)?;
    let local = search_local(&occultations, start, &target, 29.42, -98.49, 1)?;
    let heliacal = BackendHeliacal::new(&backend);
    let rising = next_heliacal_rising(
        &heliacal,
        start,
        "Venus",
        HeliacalObservation {
            geopos: Some(&[12.4964, 41.9028, 50.0]),
            ..HeliacalObservation::default()
        },
    )?;
    let identity = backend.data_identity();
    let output = serde_json::json!({
        "backend_id": BACKEND_ID,
        "data_path": identity.data_path,
        "requested_source": "LEB",
        "actual_source": "LEB",
        "source_is_requested": identity.source_is_requested,
        "global_occultations": global,
        "local_occultations": local,
        "heliacal_rising": rising,
    });
    println!("{}", serde_json::to_string_pretty(&output)?);
    Ok(())
}
