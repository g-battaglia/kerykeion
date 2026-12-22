//! Inspect standalone host-data lookup without requiring a Python runtime.
//!
//! Run with `cargo run --example host_timezone_probe -- Europe/Rome 0`.
//! `PYTHONTZPATH` replaces the default directories, including empty values;
//! relative entries emit diagnostics and are ignored. Unix time is UTC seconds.
use kerykeion_core::foundation::host_timezone::HostTimezonePaths;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut arguments = std::env::args().skip(1);
    let key = arguments.next().unwrap_or_else(|| "Europe/Rome".to_owned());
    let unix_seconds = arguments
        .next()
        .unwrap_or_else(|| "0".to_owned())
        .parse::<i64>()?;
    let paths = HostTimezonePaths::from_environment();
    for relative in &paths.ignored_relative {
        eprintln!(
            "Ignoring relative PYTHONTZPATH entry: {}",
            relative.display()
        );
    }
    let zone = paths.resolve(&key)?;
    let offset = zone.offset_at(unix_seconds)?;
    println!(
        "{} {:?} {} {}",
        zone.path.display(),
        zone.data_version,
        offset.seconds,
        offset.abbreviation
    );
    Ok(())
}
