//! Run real metadata/provenance consumers without network or a clock input.
//!
//! `cargo run -p kerykeion-backend-libephemeris --release --example offline_metadata --locked`
//! An optional explicit image path bypasses environment-backed setup.
//! Manifest review is artifact identity, not independent numerical acceptance.

use kerykeion_backend_libephemeris::{BACKEND_ID, LibEphemerisBackend};
use kerykeion_core::backend::DataIdentityService;
use kerykeion_core::backend::diagnostics::{
    CalculationModeStatus, DiagnosticsService, LebInventoryService, TraceService,
};
use kerykeion_core::foundation::points::AstrologicalPoint;
use kerykeion_core::subjects::subject::{BirthData, create_subject};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let path = args.next();
    if args.next().is_some() {
        return Err("usage: offline_metadata [path/to/base_core.leb2]".into());
    }
    let backend = match path {
        Some(path) => LibEphemerisBackend::with_leb_file(path.into())?,
        None => LibEphemerisBackend::with_default_leb_file()?,
    };
    let diagnostics = backend.diagnostics();
    let CalculationModeStatus::LibEphemeris {
        mode,
        precision_tier,
        network_policy,
    } = diagnostics.mode
    else {
        return Err("unexpected non-LibEphemeris diagnostics".into());
    };
    let inventory = backend.leb_inventory().ok_or("missing inventory channel")?;
    if !inventory.is_ready() {
        return Err(format!("inventory not ready: {:?}", inventory.error).into());
    }
    let subject = create_subject(
        &backend,
        &BirthData {
            name: "Metadata example".to_owned(),
            year: Some(1990),
            month: Some(6),
            day: Some(15),
            hour: Some(12),
            minute: Some(0),
            lat: Some(51.5),
            lng: Some(-0.12),
            tz_str: Some("Europe/London".to_owned()),
            ..BirthData::default()
        },
    )?;
    let sun = subject
        .point(AstrologicalPoint::Sun)
        .ok_or("required Sun absent")?;
    let output = serde_json::json!({
        "backend_id": BACKEND_ID,
        "engine_version": diagnostics.engine_version,
        "data_path": backend.data_identity().data_path,
        "mode": mode.as_str(), "precision_tier": precision_tier,
        "network_policy": network_policy, "files": inventory.files,
        "body_count": inventory.body_count, "sun_source": sun.source,
        "sun_precision_class": sun.precision_class, "sun_source_reviewed": sun.source_reviewed,
        "sun_stored_coverage_start_jd": sun.ephemeris_coverage_start_jd,
        "sun_stored_coverage_end_jd": sun.ephemeris_coverage_end_jd,
        "trace_empty_after_subject": backend.trace_results().ok_or("missing trace channel")?.is_empty(),
    });
    println!("{}", serde_json::to_string_pretty(&output)?);
    Ok(())
}
