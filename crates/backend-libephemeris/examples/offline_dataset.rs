//! Run a real grouped single-tier subject, with actual inventory and omissions.
//!
//! `cargo run -p kerykeion-backend-libephemeris --release --example offline_dataset --locked -- /data/libephemeris/leb base`
//! Requires all live group artifacts; no clock/geocoder/network/download.
//! Optional `--cumulative` binds the eligible set through an explicit active tier;
//! neither constructor reads environment/TOML default-tier discovery.

use kerykeion_backend_libephemeris::{BACKEND_ID, LibEphemerisBackend};
use kerykeion_core::backend::DataIdentityService;
use kerykeion_core::backend::diagnostics::LebInventoryService;
use kerykeion_core::foundation::points::AstrologicalPoint;
use kerykeion_core::subjects::subject::{BirthData, create_subject};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let directory = args
        .next()
        .ok_or("usage: offline_dataset <directory> <base|medium|extended>")?;
    let tier = args.next().ok_or("explicit tier is required")?;
    let cumulative = match args.next() {
        None => false,
        Some(value) if value == "--cumulative" => true,
        Some(_) => return Err("expected optional --cumulative".into()),
    };
    if args.next().is_some() {
        return Err("unexpected extra argument".into());
    }
    let tier_name = tier.to_str().ok_or("tier must be Unicode")?;
    let backend = if cumulative {
        LibEphemerisBackend::with_cumulative_leb_directory(directory.into(), tier_name)?
    } else {
        LibEphemerisBackend::with_leb_directory(directory.into(), tier_name)?
    };
    let subject = create_subject(
        &backend,
        &BirthData {
            name: "Grouped dataset example".to_owned(),
            year: Some(2023),
            month: Some(2),
            day: Some(25),
            hour: Some(12),
            minute: Some(0),
            lat: Some(41.9),
            lng: Some(12.5),
            tz_str: Some("Europe/Rome".to_owned()),
            active_points: Some(vec![
                AstrologicalPoint::Sun,
                AstrologicalPoint::Moon,
                AstrologicalPoint::Chiron,
                AstrologicalPoint::Ceres,
                AstrologicalPoint::Eris,
                AstrologicalPoint::InterpolatedLilith,
            ]),
            ..BirthData::default()
        },
    )?;
    let inventory = backend.leb_inventory().ok_or("missing inventory")?;
    println!(
        "{}",
        serde_json::to_string_pretty(&serde_json::json!({
            "backend_id": BACKEND_ID, "data_directory": backend.data_identity().data_path,
            "explicit_tier": tier.to_str(), "cumulative": cumulative,
        "files": inventory.files, "body_count": inventory.body_count,
            "active_points": subject.active_points, "warnings": subject.ephemeris_warnings,
            "interpolated_lilith_served": subject.point(AstrologicalPoint::InterpolatedLilith).is_some(),
        }))?
    );
    Ok(())
}
