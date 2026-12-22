//! Identifier and output layouts shared by the ephemeris adapters.

pub(crate) mod identifiers;
pub(crate) mod transport;

#[cfg(feature = "libephemeris")]
pub(crate) struct LibApi;
