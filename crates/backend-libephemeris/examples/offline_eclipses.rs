//! Execute global and observer-based eclipse factories over a real sealed LEB
//! image. Fixed 2023 inputs, tropical reporting, no downloads/provider fallback.
//!
//! Run `cargo run -p kerykeion-backend-libephemeris --example offline_eclipses
//! --locked -- [path/to/base_core.leb2]`. Otherwise the backend resolves
//! `KERYKEION_LEB_FILE`, then its documented home path. A missing/corrupt image
//! or required search failure aborts; optional metadata follows the source's
//! guarded omission rules. Success is integration evidence, not certification.

use kerykeion_backend_libephemeris::{BACKEND_ID, LibEphemerisBackend};
use kerykeion_core::backend::DataIdentityService;
use kerykeion_core::foundation::enums::ZodiacType;
use kerykeion_core::sky::eclipses::{BackendEclipses, search_from_location, search_global};

/// Bind offline data and report source identity with owned eclipse results.
/// UT Julian Days underlie event times; the San Antonio observer uses north/
/// east-positive degrees at sea level. Global duration is the local central
/// phase at greatest eclipse, not the shadow's total travel time over Earth.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let path = args.next();
    if args.next().is_some() {
        return Err("usage: offline_eclipses [path/to/base_core.leb2]".into());
    }
    let backend = match path {
        Some(path) => LibEphemerisBackend::with_leb_file(path.into())?,
        None => LibEphemerisBackend::with_default_leb_file()?,
    };
    let provider = BackendEclipses::new(&backend, ZodiacType::Tropical, None);
    let global = search_global(&provider, Some(2023), 2, ZodiacType::Tropical, None)?;
    let local = search_from_location(
        &provider,
        29.42,
        -98.49,
        Some(2023),
        1,
        ZodiacType::Tropical,
        None,
    )?;
    let identity = backend.data_identity();
    let output = serde_json::json!({
        "backend_id": BACKEND_ID,
        "data_path": identity.data_path,
        "requested_source": "LEB",
        "actual_source": "LEB",
        "source_is_requested": identity.source_is_requested,
        "zodiac_type": "Tropical",
        "global": global,
        "local": local,
    });
    println!("{}", serde_json::to_string_pretty(&output)?);
    Ok(())
}
