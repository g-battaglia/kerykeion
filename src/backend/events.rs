//! Admission and projection for native ephemeris event requests.

/// Longitude and latitude crossing searches.
pub mod crossings;

/// Gauquelin sector requests.
pub mod gauquelin;

/// Heliacal event requests and results.
pub mod heliacal;

/// Observer, horizontal coordinates and rise/set requests.
pub mod horizon;

/// Lunar occultation requests and circumstances.
pub mod occultations;

/// Raw rise and transit requests.
pub mod rise;
