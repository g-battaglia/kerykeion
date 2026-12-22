//! Typed nakshatra diagnostics shared by subject execution and its bindings.
//! Placement and ayanamsa remain in the existing Vedic/backend kernels; these
//! records carry only the selected public mode and its already-computed offset.

use crate::foundation::enums::ZodiacType;
use crate::foundation::systems::SiderealMode;

/// Existing sidereal diagnostic format before any point enrichment.
pub const SIDEREAL_MESSAGE: &str = "Nakshatras read straight off the sidereal longitudes (%s ayanamsa); nakshatra_ayanamsa is not consulted on a sidereal chart.";
/// Existing explicit legacy diagnostic format for a non-sidereal chart.
pub const LEGACY_MESSAGE: &str = "calculate_nakshatra=True with zodiac_type=%r and nakshatra_ayanamsa=None: the nakshatras are being read off longitudes that are not sidereal, so every nakshatra/pada/lord is offset by the ayanamsa (~24 deg, about two nakshatras). This is the legacy behaviour, kept only for reproducibility; pass nakshatra_ayanamsa='LAHIRI' (the default) for correct values.";
/// Existing applied-rotation diagnostic format, with an offset in degrees.
pub const SELECTED_MESSAGE: &str = "Nakshatras computed on %s-sidereal longitudes: this %s chart's positions were rotated by %.6f deg for the 27-fold division only.";

/// Severity of an application diagnostic, independent of a logging transport.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    /// Existing chart longitudes are already sidereal.
    Debug,
    /// Explicit legacy placement without sidereal rotation.
    Warning,
    /// Selected rotation for the mansion division alone.
    Info,
}

/// Actual selected branch of the optional nakshatra enrichment.
#[derive(Clone, Copy, Debug)]
pub enum Diagnostic {
    /// No rotation is needed; use the chart's own sidereal longitudes.
    Sidereal {
        /// Chart's admitted sidereal model, or `None` when unspecified.
        mode: Option<SiderealMode>,
    },
    /// Explicit legacy rule on a non-sidereal chart.
    Legacy {
        /// Original chart zodiac whose longitudes were used without rotation.
        zodiac: ZodiacType,
    },
    /// Applied rotation, in decimal degrees, without modifying chart positions.
    Selected {
        /// Selected sidereal model used only for the mansion division.
        mode: SiderealMode,
        /// Original chart zodiac retained in the public diagnostic.
        zodiac: ZodiacType,
        /// Ayanamsa subtracted from chart longitudes, in decimal degrees.
        offset: f64,
    },
}

impl Diagnostic {
    /// Public diagnostic severity; no logger state is inspected.
    pub const fn level(self) -> Level {
        match self {
            Self::Sidereal { .. } => Level::Debug,
            Self::Legacy { .. } => Level::Warning,
            Self::Selected { .. } => Level::Info,
        }
    }

    /// Exact application message from the already selected typed branch.
    pub fn message(self) -> String {
        match self {
            Self::Sidereal { mode } => {
                SIDEREAL_MESSAGE.replacen("%s", mode.map_or("None", |mode| mode.as_str()), 1)
            }
            Self::Legacy { zodiac } => LEGACY_MESSAGE.replacen(
                "%r",
                &crate::foundation::utilities::python_repr_str(zodiac.as_str()),
                1,
            ),
            Self::Selected {
                mode,
                zodiac,
                offset,
            } => SELECTED_MESSAGE
                .replacen("%s", mode.as_str(), 1)
                .replacen("%s", zodiac.as_str(), 1)
                .replacen("%.6f", &format!("{offset:.6}"), 1),
        }
    }

    /// Deliver the same record through the ordinary native logging service.
    /// Bindings may instead map it to their public logger and retain its errors.
    pub fn emit(self) {
        let message = self.message();
        match self.level() {
            Level::Debug => log::debug!(target: "kerykeion_core::subjects::subject", "{message}"),
            Level::Warning => log::warn!(target: "kerykeion_core::subjects::subject", "{message}"),
            Level::Info => log::info!(target: "kerykeion_core::subjects::subject", "{message}"),
        }
    }
}
