//! Shared assertions for the CLI registry extension.

#[allow(
    dead_code,
    reason = "Separate test binaries use different registry assertions."
)]
pub mod discepolo_api_extension;

#[allow(
    dead_code,
    reason = "Each test binary checks one part of the CLI contract."
)]
pub mod longitude_api_extension;
