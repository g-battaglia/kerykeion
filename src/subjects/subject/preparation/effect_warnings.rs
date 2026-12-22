//! Typed calculation-effect declarations and Kerykeion diagnostic text.
//!
//! Subject execution carries its actual decisions and causes. Bindings and
//! relocation share these immutable labels/fragments when delivering diagnostics;
//! there is no raw-record interpreter, iterator or mutable namespace here.

/// Existing calculation decisions carried by the private observer protocol.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    /// Failed solar altitude, preserving the diurnal assumption.
    AssumedDiurnal,
    /// Unavailable sidereal metadata, without changing calculated geometry.
    AyanamsaUnavailable,
    /// An incomplete optional-star result, with requested/served counts.
    FixedStarsIncomplete,
}
impl Decision {
    /// Original private declaration, shared by typed emission and live routing.
    pub const fn name(self) -> &'static str {
        match self {
            Self::AssumedDiurnal => "assumed_diurnal",
            Self::AyanamsaUnavailable => "ayanamsa_unavailable",
            Self::FixedStarsIncomplete => "fixed_stars_incomplete",
        }
    }
}

/// Original sect-warning fragments around the current formatted cause.
pub const SECT_PREFIX: &str = "Could not compute Sun altitude for sect classification: ";
/// Original sect assumption detail, following the current formatted cause.
pub const SECT_SUFFIX: &str = ". Defaulting to diurnal (day chart).";
/// Original ayanamsa-warning prefix, before the current formatted cause.
pub const AYANAMSA_PREFIX: &str = "Could not calculate ayanamsa value: ";
/// Original incomplete-catalog log format; counts and path remain raw operands.
pub const STARS_MESSAGE: &str = concat!(
    "Only %d of %d requested fixed stars could be calculated with ",
    "the swisseph backend; the rest are missing from the result. ",
    "The Swiss Ephemeris fixed-star catalog file ('sefstars.txt') ",
    "is not bundled with kerykeion due to licensing, and many ",
    "catalog names are Bayer abbreviations swisseph cannot address. ",
    "Download it ",
    "from https://github.com/aloistr/swisseph/tree/master/ephe ",
    "and place it in KERYKEION_EPHE_PATH (currently: %s). ",
    "Alternatively, use the libephemeris backend ",
    "(KERYKEION_BACKEND=libephemeris) which ships its own ",
    "catalog. See site/docs/swisseph_configuration.md for details."
);

/// Keep unavailable optional visual magnitude absent. Ordinary acquisition
/// failures do not omit the star; a caller cancellation retains its original
/// typed error and is never converted into optional metadata.
pub fn optional_star_magnitude(result: crate::Result<Option<f64>>) -> crate::Result<Option<f64>> {
    match result {
        Ok(value) => Ok(value),
        Err(error) if error.is_interruption() => Err(error),
        Err(_) => Ok(None),
    }
}

/// Format the catalog diagnostic from actual requested/served counts.
/// A partial catalog warns once per process; an empty result warns on every
/// request. The warning is marked before delivery, including a failed logger.
/// The data path is the public configuration captured by the caller, not an
/// inferred source or another environment read. No geometry is calculated.
pub fn fixed_stars_warning(
    engine: crate::backend::EngineId,
    attempted: usize,
    calculated: usize,
    path: Option<&str>,
) -> Option<String> {
    use std::sync::atomic::{AtomicBool, Ordering};
    static WARNED: AtomicBool = AtomicBool::new(false);
    if engine != crate::backend::EngineId::Swiss || attempted == 0 || calculated >= attempted {
        return None;
    }
    let warned = WARNED.swap(true, Ordering::Relaxed);
    if calculated != 0 && warned {
        return None;
    }
    Some(
        STARS_MESSAGE
            .replacen("%d", &calculated.to_string(), 1)
            .replacen("%d", &attempted.to_string(), 1)
            .replacen(
                "%s",
                path.filter(|path| !path.is_empty()).unwrap_or("<unset>"),
                1,
            ),
    )
}
