//! Astrology calculations, application rules and chart rendering.
//!
//! Core provides typed models, angular/time mathematics, subject factories,
//! searches, reports and SVG rendering without requiring Python or Pydantic.
//! A typical chart flow is [`AstrologicalSubjectFactory`] → [`Subject`] →
//! [`ChartDataFactory`] → [`ChartData`] → [`ChartDrawer`].
//!
//! # Start without ephemeris data
//!
//! Pure geometry needs no backend or downloaded files. For example, normalize
//! a wrapped longitude and measure a separation across the zodiac origin:
//!
//! ```
//! use kerykeion_core::foundation::angles::{angular_separation, normalize_degree};
//!
//! assert_eq!(normalize_degree(-30.0), 330.0);
//! assert_eq!(angular_separation(350.0, 10.0), 20.0);
//! ```
//!
//! # Backends and fallible operations
//!
//! Astronomical calls receive an implementation of [`backend::EphemerisBackend`]
//! or the narrower service they require. Application composition selects the
//! native `LibEphemeris` adapter by default. Disable default features to supply
//! your own implementation.
//! Required resources, units, time scales and supported combinations belong to
//! the selected service's contract, not to the spelling of a floating-point type.
//!
//! Fallible APIs return [`Result`] with [`KerykeionError`]. Rust callers can
//! propagate errors with `?`; the separate Python binding maps them to public
//! exceptions. [`COMPATIBILITY_TARGET`] identifies the Python API/application
//! reference, not a requirement that Rust builder signatures match Python ones.

/// Astrological relationships, dignity, dominance and chart comparisons.
pub mod analysis;
/// Selected ephemeris engines and their calculation services.
pub mod backend;
/// Chart settings and translations.
pub mod configuration;
/// Shared models, civil time, errors and numerical types.
pub mod foundation;
/// SVG charts, side tables and packaged drawing assets.
pub mod rendering;
/// Text reports from computed charts.
pub mod reports;
/// Astronomical event searches and ephemeris series.
pub mod sky;
/// Subject and chart-data construction.
pub mod subjects;
/// Predictive techniques and chart searches.
pub mod techniques;

mod platform;

#[cfg(feature = "libephemeris")]
pub use backend::LibEphemerisBackend;

pub use backend::platform_home;
pub use foundation::error::{KerykeionError, Result};
pub use rendering::charts::{ChartDrawer, ChartDrawerOptions, SvgRenderOptions};
pub use subjects::chart_data::{ChartData, ChartDataFactory, ChartDataOptions};
pub use subjects::{AstrologicalSubjectFactory, CompositeSubjectFactory, Subject, SubjectBuilder};

/// Python release defining the public API and application compatibility contract.
pub const COMPATIBILITY_TARGET: &str = "6.1.1";
