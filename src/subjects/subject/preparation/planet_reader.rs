//! Typed planetary acquisition outcomes, diagnostics and public Lot formulas.
//! Ordinary point production uses the existing backend and request-local typed
//! services. No namespace, object arithmetic or raw model interpreter lives here.

/// Numeric lexical kind for a directly invoked public Lot formula.
/// Longitude units are degrees; ordinary subject acquisition uses binary64.
/// Integer arithmetic is checked within the admitted signed 64-bit domain.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ArabicPartOperand {
    /// Integral longitude in degrees, with checked signed 64-bit intermediates.
    Integer(i64),
    /// Binary64 longitude in degrees; mixed expressions retain this numeric kind.
    Float(f64),
}

impl ArabicPartOperand {
    fn as_f64(self) -> f64 {
        match self {
            Self::Integer(value) => value as f64,
            Self::Float(value) => value,
        }
    }

    fn add(self, other: Self) -> crate::Result<Self> {
        match (self, other) {
            (Self::Integer(left), Self::Integer(right)) => {
                left.checked_add(right).map(Self::Integer).ok_or_else(|| {
                    crate::KerykeionError::InvalidConfiguration(
                        "Arabic part integer arithmetic exceeds signed 64-bit capacity".into(),
                    )
                })
            }
            (left, right) => Ok(Self::Float(left.as_f64() + right.as_f64())),
        }
    }

    fn subtract(self, other: Self) -> crate::Result<Self> {
        match (self, other) {
            (Self::Integer(left), Self::Integer(right)) => {
                left.checked_sub(right).map(Self::Integer).ok_or_else(|| {
                    crate::KerykeionError::InvalidConfiguration(
                        "Arabic part integer arithmetic exceeds signed 64-bit capacity".into(),
                    )
                })
            }
            (left, right) => Ok(Self::Float(left.as_f64() - right.as_f64())),
        }
    }
}

/// Evaluate a public Lot expression with its original integer/float result kind.
/// This is the same existing addition/subtraction kernel used by typed subjects;
/// it does not normalize the resulting longitude or acquire any ephemeris data.
///
/// # Errors
/// Integer intermediate results outside i64 fail explicitly rather than wrap.
pub fn arabic_part_value(
    asc: ArabicPartOperand,
    added: ArabicPartOperand,
    subtracted: ArabicPartOperand,
) -> crate::Result<ArabicPartOperand> {
    crate::configuration::settings::arabic_part_formula_with(
        asc,
        added,
        subtracted,
        ArabicPartOperand::add,
        ArabicPartOperand::subtract,
    )
}

/// One admitted public Lot entry in configuration iteration order.
/// Names and prerequisite values are canonical point identities. Required
/// positions are passed to the formula in this exact order, in degrees.
#[derive(Debug, Clone)]
pub struct ArabicPartDefinition {
    /// Canonical Lot identity assigned to the resulting astrological point.
    pub name: crate::foundation::points::AstrologicalPoint,
    /// Prerequisite points in the exact positional order passed to the formula.
    pub required: Vec<crate::foundation::points::AstrologicalPoint>,
}

/// Caller-supplied Lot formulas over typed longitudes.
///
/// Implementations own one immutable configuration captured at the public
/// boundary. The subject executor still acquires all prerequisites, selects
/// day/night, normalizes the result and builds the ordinary point. Core's
/// absent/default service uses its existing native Arabic-Part kernels.
pub trait ArabicPartFormulas {
    /// Admitted names and prerequisites, without acquiring a position.
    fn parts(&self) -> &[ArabicPartDefinition];
    /// Evaluate one configured formula on ordered absolute degrees.
    ///
    /// # Errors
    /// Propagates the supplied formula's original failure. No retry, fallback,
    /// normalization or ephemeris call belongs to this extension boundary.
    fn formula(&self, index: usize, is_diurnal: bool, positions: &[f64]) -> crate::Result<f64>;
}

/// Selection/admission outcome; omitted bodies never become native fallbacks.
pub enum Acquisition<S> {
    /// No raw acquisition is supplied; use the existing typed native backend.
    Native,
    /// Source optional handler omitted the body after its actual partial effects.
    Omitted,
    /// Raw model succeeded; checked scalar admission follows the source handler.
    Sample(S),
}

/// Project a typed required-position failure through the existing public rule.
/// Julian days retain normal float spelling; the actual acquisition cause is
/// owned by the application error, without changing its category or retrying.
pub fn required_typed_error(
    name: &str,
    julian_day: f64,
    cause: crate::KerykeionError,
) -> crate::KerykeionError {
    if cause.is_interruption() {
        return cause;
    }
    crate::KerykeionError::ApplicationWithCause {
        message: format!(
            "Cannot calculate {name} for JD {julian_day}: {cause}. The date is likely outside the range covered by the loaded ephemeris data.",
        ),
        cause: Box::new(cause),
    }
}

/// Classify the tropical apparent-geocentric context without live flag getters.
/// This retains the existing private reader operand; raw model acquisition uses
/// the same Source handler in either context and never shortcuts on this marker.
pub fn default_request(request: &crate::backend::PositionRequest) -> bool {
    request.zodiac == crate::foundation::enums::ZodiacType::Tropical
        && request.perspective == crate::foundation::systems::Perspective::ApparentGeocentric
        && request.planetocentric_center.is_none()
}

/// Project the native identity descriptor through the same
/// source-label/precision owners as typed points. Unknown identity stays unknown;
/// this consumes an actual native record, never a synthetic returned flag guess.
pub fn native_identity_labels(engine: &str, source: &str) -> Option<(String, String)> {
    use crate::backend::{EngineId, EphemerisSource};
    let source = match source {
        "analytical" => EphemerisSource::Analytical,
        "swiss_files" => EphemerisSource::SwissFiles,
        "jpl" => EphemerisSource::Jpl,
        "leb" => EphemerisSource::Leb,
        "spk" => EphemerisSource::Spk,
        _ => EphemerisSource::Other,
    };
    let engine = match engine {
        "swiss" => EngineId::Swiss,
        "libephemeris" => EngineId::LibEphemeris,
        _ => return None,
    };
    let label = super::super::points::star_source_label(engine, source);
    let precision =
        crate::backend::diagnostics::precision_class_for_source_label(&label).to_owned();
    Some((label, precision))
}

/// Actual metadata detached from a selected native operation, never a caller
/// replacement. Source-fallback identity reuses existing typed label policy.
#[derive(Clone)]
pub struct NativeMetadata {
    /// Actual served label.
    pub source: String,
    /// Existing descriptive precision label.
    pub precision_class: String,
    /// Requested label only when the actual identity reports a fallback.
    pub requested_source: Option<String>,
}

/// Project an actual native identity without inferring missing inventory or
/// source from a synthetic result tuple. Unknown engines retain absent metadata.
pub fn native_metadata(
    engine: &str,
    source: &str,
    requested: &str,
    is_requested: bool,
) -> Option<NativeMetadata> {
    let (source, precision_class) = native_identity_labels(engine, source)?;
    let requested_source = if is_requested {
        None
    } else {
        native_identity_labels(engine, requested).map(|value| value.0)
    };
    Some(NativeMetadata {
        source,
        precision_class,
        requested_source,
    })
}

/// Apply an explicit analytical source to already-admitted native flag bits.
///
/// Replace only the three ephemeris-source bits with the analytical flag (4). Keep
/// every frame, speed and format bit, and retain the original mask for every
/// other selection. Integer/domain admission remains the existing native
/// method's argument transport; no data path, fallback or result is invented.
pub fn native_source_flags(flags: i32, analytical: bool) -> i32 {
    if analytical { (flags & !7) | 4 } else { flags }
}
