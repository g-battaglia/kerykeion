//! Typed public import configuration.
pub mod import;

/// Explicit refusal when a LEB search directory requires local SPK registration.
pub const LOCAL_SPK_UNAVAILABLE: &str =
    "Automatic local SPK registration is unavailable in the native LEB facade.";

/// Detect a nonempty directory containing a local SPK through typed IO checks.
/// The supplied predicates own their filesystem access and original errors.
/// Empty paths and non-directories need no scan; the first failure propagates.
/// No ephemeris file is opened, registered or downloaded by this decision.
pub fn local_spk_present<E>(
    truthy: impl FnOnce() -> Result<bool, E>,
    directory: impl FnOnce() -> Result<bool, E>,
    any_spk: impl FnOnce() -> Result<bool, E>,
) -> Result<bool, E> {
    Ok(truthy()? && directory()? && any_spk()?)
}
