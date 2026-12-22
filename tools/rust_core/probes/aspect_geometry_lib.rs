//! Compare the locked `LibEphemeris` SDK with Core's selected angular adapter.

mod geometry_protocol;

use kerykeion_core::backend::libephemeris::LibEphemerisBackend;

/// Check signed differences in degrees without opening an ephemeris session.
///
/// # Errors
/// Returns an error on invalid input pairs or failed stream I/O.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    geometry_protocol::compare(
        libephemeris_core::utils::difdeg2n,
        LibEphemerisBackend::signed_degree_difference,
    )
}
