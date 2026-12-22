//! Library-level error taxonomy.
//!
//! Every fallible public API in this crate returns [`KerykeionError`]. The
//! variants distinguish caller mistakes (invalid input or configuration) from
//! backend failures (missing data, no convergence, unsupported capabilities)
//! so that factories can decide between failing loudly — required positions
//! must never become zeros or absent points — and recording a structured
//! warning for a source-defined optional omission.
//!
//! [`ErrorKind`] gives consumers a category they can handle without parsing
//! the diagnostic. Structured details name the rejected values or retain the
//! original failure. Subjects expose optional omissions through warnings and
//! carry backend details through the error chain for failed operations.

use std::{fmt, sync::Arc};

/// First invalid civil component retained by native date validation.
/// Values and bounds are captured before narrowing or constructing a datetime;
/// presentation never repeats validation or changes the calendar decision.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CivilComponentError {
    /// Civil year lies outside the supported 1..=9999 CE range.
    Year {
        /// Rejected astronomical year number.
        value: i32,
    },
    /// Month lies outside 1..=12.
    Month {
        /// Rejected month number.
        value: i32,
    },
    /// Day lies outside the already selected month's calendar bounds.
    Day {
        /// Year used by the native leap-year rule.
        year: i32,
        /// Valid month number, in 1..=12.
        month: i32,
        /// Rejected day number.
        value: i32,
        /// Last day of that month, as computed during validation.
        maximum: u8,
    },
    /// Hour lies outside 0..=23.
    Hour {
        /// Rejected whole civil hour.
        value: i32,
    },
    /// Minute lies outside 0..=59.
    Minute {
        /// Rejected whole civil minute.
        value: i32,
    },
    /// Second lies outside 0..=59.
    Second {
        /// Rejected whole civil second.
        value: i32,
    },
}

impl fmt::Display for CivilComponentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Year { value } => write!(f, "year must be in 1..9999, not {value}"),
            Self::Month { value } => write!(f, "month must be in 1..12, not {value}"),
            Self::Day {
                year,
                month,
                value,
                maximum,
            } => write!(
                f,
                "day {value} must be in range 1..{maximum} for month {month} in year {year}"
            ),
            Self::Hour { value } => write!(f, "hour must be in 0..23, not {value}"),
            Self::Minute { value } => write!(f, "minute must be in 0..59, not {value}"),
            Self::Second { value } => write!(f, "second must be in 0..59, not {value}"),
        }
    }
}

/// One component of an ordered canonical model-field error path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelErrorLocation {
    /// Original declaration field name.
    Field(String),
    /// Original sequence element position.
    Index(usize),
}

/// One ordinary field failure retained before model construction.
///
/// Records keep declaration order and original JSON input. A missing field
/// carries its containing object; a rejected value carries that value. The
/// diagnostic code/context are selected by the field rule, never parsed from
/// a human message. Native capacity failures remain separate checked errors.
#[derive(Debug, Clone, PartialEq)]
pub struct ModelFieldError<I = serde_json::Value> {
    /// Field names and list indexes from the outer model to the failed field.
    pub location: Vec<ModelErrorLocation>,
    /// Canonical structured diagnostic identifier.
    pub code: &'static str,
    /// Field diagnostic without location, CLI prefix or exception class.
    pub message: String,
    /// Original JSON input at this failure boundary.
    pub input: I,
    /// Original ordered operand at the same validation stage, when supplied by
    /// the JSON reader. Typed-only callers retain None; this metadata changes
    /// neither admitted values nor field locations or diagnostic classification.
    pub ordered_input: Option<Arc<crate::foundation::json::Value>>,
    /// Structured rule parameters, such as the declared literal vocabulary.
    pub context: Option<serde_json::Map<String, serde_json::Value>>,
}
impl<I> ModelFieldError<I> {
    /// Join the retained path for the existing clean first-error presentation.
    /// Empty model-root paths remain empty; no location is inferred from text.
    pub fn location_text(&self) -> String {
        self.location
            .iter()
            .map(|component| match component {
                ModelErrorLocation::Field(name) => name.clone(),
                ModelErrorLocation::Index(index) => index.to_string(),
            })
            .collect::<Vec<_>>()
            .join(".")
    }
}

/// A malformed value and its original Rust cause, when an operation supplied one.
#[derive(Clone, Debug)]
pub struct InvalidValueError {
    /// Distinguish a numeric range refusal from other invalid operands.
    kind: ErrorKind,
    /// Diagnostic for the rejected input, before frontend formatting.
    message: String,
    /// Original failure when a checked operation rejected the operand.
    source: Option<Arc<dyn std::error::Error + Send + Sync>>,
}

impl InvalidValueError {
    /// Original admission diagnostic without frontend formatting.
    pub fn message(&self) -> &str {
        &self.message
    }
}

/// Compare the reported input failure, not the identity of the underlying error.
impl PartialEq for InvalidValueError {
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind && self.message == other.message
    }
}

/// How a call site may treat a failure returned by an extension callback.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CallbackKind {
    /// Interruption that must escape optional-calculation recovery paths.
    Interrupted,
    /// The callback rejected the value of an operand.
    InvalidValue,
    /// The callback rejected the type of an operand.
    InvalidType,
    /// The callback's numeric conversion exceeded its destination range.
    OutOfRange,
    /// The callback required a field that was unavailable.
    MissingField,
    /// The callback could not complete its operation.
    Failed,
}

/// The exact failure returned by a callback, retained as an owned Rust source.
#[derive(Clone, Debug)]
pub struct CallbackError {
    kind: CallbackKind,
    message: String,
    source: Arc<dyn std::error::Error + Send + Sync>,
}

impl CallbackError {
    /// Failure category for callers that distinguish interruption or invalid input.
    pub const fn kind(&self) -> CallbackKind {
        self.kind
    }

    /// Original source. A binding can recover the same host object by downcasting.
    pub fn original(&self) -> &(dyn std::error::Error + Send + Sync + 'static) {
        self.source.as_ref()
    }
}

impl PartialEq for CallbackError {
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind && self.message == other.message
    }
}

/// Why a civil instant could not be resolved in the requested timezone.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TimezoneErrorKind {
    /// No timezone with the selected key could be loaded.
    Unknown,
    /// More than one instant matches the stated wall time.
    Ambiguous,
    /// The local clock skipped the stated wall time.
    Nonexistent,
}

/// The category of a failure, independent of how a caller presents it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ErrorKind {
    /// A supplied value lies outside the accepted vocabulary or domain.
    InvalidValue,
    /// The value has a different type or shape than the operation requires.
    InvalidType,
    /// The selected configuration cannot be applied.
    InvalidConfiguration,
    /// A requested number cannot be represented in the destination range.
    OutOfRange,
    /// A calendar component or instant lies outside the representable range.
    CivilRange,
    /// A geographic coordinate lies outside the supported range.
    InvalidCoordinates,
    /// An explicitly selected set of points contains no admissible points.
    EmptySelection,
    /// The named value is absent from the relevant vocabulary or table.
    UnknownKey,
    /// A required field is absent.
    MissingField,
    /// An indexed collection has no entry at the requested position.
    MissingIndex,
    /// The timezone or its local civil time could not be resolved.
    Timezone(TimezoneErrorKind),
    /// A model rule or field validator refused the input.
    ModelValidation,
    /// An application constraint prevented the requested operation.
    Application,
    /// The chosen backend, data or required calculation failed.
    Backend,
    /// The backend could not compute a position required for the subject.
    RequiredCalculation,
    /// The backend could not compute an optional position required by a caller.
    OptionalCalculation,
    /// The chosen backend or build does not provide the requested operation.
    Unsupported,
    /// A remote lookup failed.
    Network,
    /// An input or output operation failed.
    Io(std::io::ErrorKind),
    /// The requested search exceeds the supported number of samples.
    SamplingLimit,
    /// A caller-provided callback failed.
    Callback,
    /// An operation could not complete because an external service or resource refused it.
    OperationFailed,
    /// An invariant required by the implementation was broken.
    Internal,
}

/// Native cause and category of an input or output failure.
#[derive(Clone, Debug)]
pub struct IoCause {
    kind: std::io::ErrorKind,
    source: Option<Arc<dyn std::error::Error + Send + Sync>>,
}

impl IoCause {
    /// Portable category reported by the reader or writer.
    pub const fn kind(&self) -> std::io::ErrorKind {
        self.kind
    }
}

impl PartialEq for IoCause {
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind
    }
}

/// Errors produced by chart calculation, configuration and time resolution.
///
/// Each variant documents whether the caller can retry with different input
/// ([`KerykeionError::is_user_error`]) or whether the failure comes from the
/// ephemeris backend or its data.
#[derive(Debug, Clone, PartialEq)]
pub enum KerykeionError {
    /// An extension callback returned an error that remains owned by the caller.
    Callback(CallbackError),
    /// An operand falls outside the operation's accepted domain.
    InvalidValue(InvalidValueError),
    /// The indexed entry is absent from the supplied data table.
    MissingIndex(String),
    /// A date/time component is out of range or of the wrong shape
    /// (month 13, February 30, non-numeric component, ...).
    InvalidDateTime(String),
    /// The IANA timezone key is unknown, empty, or unreadable.
    UnknownTimezone(String),
    /// A wall time occurs twice (fall-back fold) and no `is_dst` choice
    /// selected a reading.
    AmbiguousWallTime(String),
    /// A wall time never occurred (spring-forward gap) and no `is_dst`
    /// choice selected a reading.
    NonexistentWallTime(String),
    /// The UTC instant of a local time is unrepresentable (before 1 CE or
    /// after 9999 CE).
    UnrepresentableInstant(String),
    /// An enumeration value is unknown: zodiac type, sidereal mode, house
    /// system, perspective, or an `active_points` entry that is neither a
    /// valid point name nor a redirectable fixed-star name.
    UnknownValue {
        /// Which setting holds the bad value (e.g. `"houses_system_identifier"`).
        setting: &'static str,
        /// The rejected value.
        value: String,
    },
    /// A valid value combined incompatibly with another (sidereal mode with
    /// a tropical zodiac, `USER` mode without its epoch parameters,
    /// topocentric perspective without observer coordinates, ...).
    InvalidConfiguration(String),
    /// A named configuration failed because one of its values was invalid.
    InvalidConfigurationWithCause {
        /// The rejected configuration and the relevant limit.
        message: String,
        /// The specific failure encountered while validating that configuration.
        cause: Box<KerykeionError>,
    },
    /// First canonical model-input validation failure, without frontend formatting.
    /// The location is the original dotted field path (empty for the model root)
    /// and the message is the selected schema diagnostic. Model admission stays
    /// distinct from a calculation or an explicit application-rule failure.
    ModelValidation {
        /// Original first-error field location, without a CLI prefix.
        location: String,
        /// Original first-error message, without location or stderr formatting.
        message: String,
    },
    /// Ordered ordinary field errors from a canonical model declaration.
    /// The collector constructs this only with a nonempty list of field and
    /// ordered model-rule failures, before decoded model storage. This carries no synthetic
    /// cause or traceback; frontends choose first-error or complete presentation.
    ModelValidationErrors {
        /// Canonical declaration or outer schema title. Model declarations borrow
        /// their fixed name; container schemas own their composed caption.
        model: std::borrow::Cow<'static, str>,
        /// Ordinary field and model-rule failures in validation order.
        errors: Vec<ModelFieldError>,
    },
    /// Ordered ordinary failures whose original JSON operands require lossless
    /// native storage. The declaration selects this carrier before validation;
    /// it is never a fallback after a typed-capacity failure. Empty lists are
    /// not produced by the collector. There is no synthetic cause or traceback.
    ModelValidationRawErrors {
        /// Canonical declaration or outer schema title.
        model: std::borrow::Cow<'static, str>,
        /// Original arbitrary integers and ordered child/model inputs.
        errors: Vec<ModelFieldError<crate::foundation::json::Value>>,
    },
    /// A canonical application rule explicitly raised `KerykeionException`.
    /// Its original diagnostic remains distinct from validation and backend
    /// failures. Python keeps the application class; standalone CLI uses 5.
    ApplicationError(String),
    /// A canonical application rule explicitly raised from a retained error.
    /// The application class/message stay distinct from the original cause;
    /// ordinary handled context and native backing sources are not substituted
    /// for this explicit relationship. Existing non-causal constructors remain
    /// unchanged. Python preserves raise-from semantics; CLI uses application 5.
    ApplicationWithCause {
        /// Original application diagnostic, without a frontend prefix.
        message: String,
        /// Explicit original cause in the existing neutral error domain.
        cause: Box<KerykeionError>,
    },
    /// An operand has the wrong type or shape for the requested operation.
    InvalidType(String),
    /// An operation could not complete because an external service or resource refused it.
    OperationFailed(String),
    /// A numeric or duration conversion exceeded the destination range.
    NumericalOverflow(String),
    /// A required field was absent from the model being processed.
    MissingField {
        /// Original attribute name selected by the operation.
        name: &'static str,
        /// Original diagnostic, without an added domain-error prefix.
        message: String,
    },
    /// `active_points` was explicitly empty, or filtering emptied it where
    /// an empty list would silently mean "no filter".
    EmptyActivePoints(String),
    /// A geographic coordinate is geometrically impossible
    /// (`|lat| > 90`, non-finite or out-of-range longitude).
    InvalidCoordinates(String),
    /// A required position (Sun, Moon, houses, ...) could not be computed,
    /// typically because the date is outside the loaded ephemeris coverage.
    /// Unlike optional points this always fails the whole subject.
    RequiredCalculationFailed {
        /// Point that could not be computed (e.g. `"Sun"`).
        point: String,
        /// Julian Day (UT) that was requested.
        julian_day: f64,
        /// Backend detail, kept for logs; never placed in the public model.
        detail: String,
    },
    /// An optional point was omitted. Carried inside the error chain only
    /// when the omission itself must abort a dependent computation; the
    /// normal path records an [`crate::foundation::models::EphemerisWarning`] instead.
    OptionalPointOmitted {
        /// Point that could not be computed.
        point: String,
        /// Julian Day (UT) that was requested.
        julian_day: f64,
        /// Backend detail for logs.
        detail: String,
    },
    /// The requested operation is not supported by the active backend in the
    /// current configuration (planetocentric positions on an analytical
    /// ephemeris, a house system the engine rejects, a missing star catalog,
    /// ...). Required uses fail; optional uses degrade to warnings.
    UnsupportedCapability {
        /// What was requested (e.g. `"planetocentric positions"`).
        operation: String,
        /// Why it is unavailable (backend identity, missing data, ...).
        reason: String,
    },
    /// A requested series exceeds the library's sampling ceiling (exit 8);
    /// nothing was computed. Retrying with a narrower date range or a
    /// larger `--step` (or lifting the ceiling with `--no-limit`) may
    /// succeed.
    ///
    /// This is the typed analogue of the pinned `kerykeion-cli`
    /// `SamplingLimitError` (a `ValueError` subclass raised by
    /// `commands/series.py::_sampled`); the message preserves the pinned
    /// wording verbatim. The CLI maps the exit code.
    SamplingLimit(String),
    /// A CLI handler invariant failed: a command signature omits subject
    /// flags (`commands/_shared.py::_subject_from` raises `AssertionError`).
    /// This is a programming error in the command table, not bad user
    /// input; retrying with different input will fail again.
    ///
    /// The message preserves the pinned wording verbatim. The CLI reports
    /// this invariant failure as exit 1.
    InternalError(String),
    /// The backend reported an error that maps to none of the above
    /// (I/O failure, no convergence, corrupt data file, ...).
    BackendFailure(String),
    /// A GeoNames/network lookup failed: the service is unreachable, the
    /// binary ships sealed, or the payload has no usable data.
    ///
    /// This is the typed analogue of the pinned CLI `errors.classify`
    /// network arm (`URLError`/`RequestException` → exit 7, documented as
    /// "a network error (GeoNames unreachable…)"): the injectable
    /// [`crate::subjects::location::GeonamesTransport`] boundary is where network
    /// failures surface in this architecture. The message preserves the
    /// source lookup texts verbatim (`Missing data from geonames: …`,
    /// `Could not resolve the timezone for coordinates …`,
    /// `Invalid coordinates from geonames …`). Like [`KerykeionError::BackendFailure`],
    /// retrying with the same input fails again.
    NetworkError(String),
    /// Reading a selected input file or writing an artifact failed, or the
    /// resolved output target escaped its directory.
    ///
    /// The diagnostic includes the selected operation. The cause retains the
    /// portable category and the original error when supplied by the operation.
    IoError {
        /// Selected input or output file at the failure boundary.
        path: String,
        /// Diagnostic describing which operation failed.
        message: String,
        /// Portable category and any original native error.
        cause: IoCause,
    },
}

impl KerykeionError {
    /// Preserve a checked filesystem error and the path selected by the caller.
    pub fn from_io(
        path: impl Into<String>,
        message: impl Into<String>,
        source: std::io::Error,
    ) -> Self {
        Self::io_with_source(path, message, source.kind(), source)
    }

    /// Report a refused path before attempting I/O.
    pub fn io_diagnostic(
        path: impl Into<String>,
        message: impl Into<String>,
        kind: std::io::ErrorKind,
    ) -> Self {
        Self::IoError {
            path: path.into(),
            message: message.into(),
            cause: IoCause { kind, source: None },
        }
    }

    /// Report a failed I/O stage that returned a non-OS source, such as a decoder.
    pub fn io_with_source(
        path: impl Into<String>,
        message: impl Into<String>,
        kind: std::io::ErrorKind,
        source: impl std::error::Error + Send + Sync + 'static,
    ) -> Self {
        Self::IoError {
            path: path.into(),
            message: message.into(),
            cause: IoCause {
                kind,
                source: Some(Arc::new(source)),
            },
        }
    }

    /// Report an invalid operand without inventing a lower-level cause.
    pub fn value_error(message: impl Into<String>) -> Self {
        Self::InvalidValue(InvalidValueError {
            kind: ErrorKind::InvalidValue,
            message: message.into(),
            source: None,
        })
    }

    /// Report an invalid operand while retaining the actual lower-level failure.
    pub fn value_error_with_source(
        message: impl Into<String>,
        source: impl std::error::Error + Send + Sync + 'static,
    ) -> Self {
        Self::InvalidValue(InvalidValueError {
            kind: ErrorKind::InvalidValue,
            message: message.into(),
            source: Some(Arc::new(source)),
        })
    }

    /// Retain a producer's numeric range failure and the rejected operand's limits.
    #[cfg(feature = "libephemeris")]
    pub(crate) fn range_error_with_source(
        message: impl Into<String>,
        source: impl std::error::Error + Send + Sync + 'static,
    ) -> Self {
        Self::InvalidValue(InvalidValueError {
            kind: ErrorKind::OutOfRange,
            message: message.into(),
            source: Some(Arc::new(source)),
        })
    }

    /// Carry a callback failure through Core without replacing its source.
    pub fn from_callback(
        kind: CallbackKind,
        message: String,
        source: impl std::error::Error + Send + Sync + 'static,
    ) -> Self {
        Self::Callback(CallbackError {
            kind,
            message,
            source: Arc::new(source),
        })
    }

    /// Callback category, when this failure arose in a callback.
    pub fn callback_kind(&self) -> Option<CallbackKind> {
        match self {
            Self::Callback(error) => Some(error.kind()),
            _ => None,
        }
    }

    /// Whether a callback requested interruption of the enclosing computation.
    pub fn is_interruption(&self) -> bool {
        self.callback_kind() == Some(CallbackKind::Interrupted)
    }

    /// Classify the failure without evaluating its message or original cause.
    pub const fn kind(&self) -> ErrorKind {
        match self {
            Self::InvalidValue(error) => error.kind,
            Self::InvalidType(_) => ErrorKind::InvalidType,
            Self::InvalidConfiguration(_) | Self::InvalidConfigurationWithCause { .. } => {
                ErrorKind::InvalidConfiguration
            }
            Self::EmptyActivePoints(_) => ErrorKind::EmptySelection,
            Self::InvalidDateTime(_) | Self::UnrepresentableInstant(_) => ErrorKind::CivilRange,
            Self::NumericalOverflow(_) => ErrorKind::OutOfRange,
            Self::InvalidCoordinates(_) => ErrorKind::InvalidCoordinates,
            Self::UnknownValue { .. } => ErrorKind::UnknownKey,
            Self::MissingField { .. } => ErrorKind::MissingField,
            Self::MissingIndex(_) => ErrorKind::MissingIndex,
            Self::UnknownTimezone(_) => ErrorKind::Timezone(TimezoneErrorKind::Unknown),
            Self::AmbiguousWallTime(_) => ErrorKind::Timezone(TimezoneErrorKind::Ambiguous),
            Self::NonexistentWallTime(_) => ErrorKind::Timezone(TimezoneErrorKind::Nonexistent),
            Self::ModelValidation { .. }
            | Self::ModelValidationErrors { .. }
            | Self::ModelValidationRawErrors { .. } => ErrorKind::ModelValidation,
            Self::ApplicationError(_) | Self::ApplicationWithCause { .. } => ErrorKind::Application,
            Self::RequiredCalculationFailed { .. } => ErrorKind::RequiredCalculation,
            Self::OptionalPointOmitted { .. } => ErrorKind::OptionalCalculation,
            Self::BackendFailure(_) => ErrorKind::Backend,
            Self::UnsupportedCapability { .. } => ErrorKind::Unsupported,
            Self::NetworkError(_) => ErrorKind::Network,
            Self::IoError { cause, .. } => ErrorKind::Io(cause.kind()),
            Self::SamplingLimit(_) => ErrorKind::SamplingLimit,
            Self::Callback(_) => ErrorKind::Callback,
            Self::OperationFailed(_) => ErrorKind::OperationFailed,
            Self::InternalError(_) => ErrorKind::Internal,
        }
    }

    /// Whether the error is caused by caller input and new input may succeed.
    ///
    /// `false` means the failure comes from the backend, its data, or the
    /// requested capability: retrying with the same input will fail again.
    pub fn is_user_error(&self) -> bool {
        if let Self::Callback(error) = self {
            return error.kind() == CallbackKind::InvalidValue;
        }
        matches!(
            self,
            Self::InvalidValue(_)
                | Self::InvalidDateTime(_)
                | Self::UnknownTimezone(_)
                | Self::AmbiguousWallTime(_)
                | Self::NonexistentWallTime(_)
                | Self::UnrepresentableInstant(_)
                | Self::UnknownValue { .. }
                | Self::InvalidConfiguration(_)
                | Self::InvalidConfigurationWithCause { .. }
                | Self::ModelValidation { .. }
                | Self::ModelValidationErrors { .. }
                | Self::ModelValidationRawErrors { .. }
                | Self::ApplicationError(_)
                | Self::ApplicationWithCause { .. }
                | Self::InvalidType(_)
                | Self::SamplingLimit(_)
                | Self::EmptyActivePoints(_)
                | Self::InvalidCoordinates(_)
                | Self::IoError { .. }
        )
    }
}

impl fmt::Display for KerykeionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Callback(error) => f.write_str(&error.message),
            Self::InvalidValue(error) => f.write_str(error.message()),
            Self::MissingIndex(message) => f.write_str(message),
            Self::InvalidDateTime(msg) => write!(f, "Invalid birth date/time component: {msg}"),
            Self::UnknownTimezone(key) => {
                f.write_str(&crate::foundation::time::timezone_admission::diagnostic(
                    &crate::foundation::utilities::python_repr_str(key),
                ))
            }
            Self::AmbiguousWallTime(msg) => write!(f, "Ambiguous time error! {msg}"),
            Self::NonexistentWallTime(msg) => write!(f, "Non-existent time error! {msg}"),
            Self::UnrepresentableInstant(msg) => write!(f, "{msg}"),
            Self::UnknownValue { setting, value } => {
                write!(f, "'{value}' is not a valid {setting}!")
            }
            Self::InvalidConfiguration(msg)
            | Self::ApplicationError(msg)
            | Self::InvalidType(msg)
            | Self::OperationFailed(msg)
            | Self::NumericalOverflow(msg) => f.write_str(msg),
            Self::ModelValidation { location, message } => {
                if location.is_empty() {
                    f.write_str(message)
                } else {
                    write!(f, "{location}: {message}")
                }
            }
            Self::ModelValidationErrors { errors, .. } => model_error_display(f, errors),
            Self::ModelValidationRawErrors { errors, .. } => model_error_display(f, errors),
            Self::ApplicationWithCause { message, .. }
            | Self::InvalidConfigurationWithCause { message, .. } => f.write_str(message),
            Self::MissingField { message, .. } => f.write_str(message),
            Self::SamplingLimit(msg) => write!(f, "{msg}"),
            Self::InternalError(msg) => write!(f, "{msg}"),
            Self::EmptyActivePoints(msg) => write!(f, "{msg}"),
            Self::InvalidCoordinates(msg) => write!(f, "{msg}"),
            Self::RequiredCalculationFailed {
                point,
                julian_day,
                detail,
            } => write!(
                f,
                "Cannot calculate {point} for JD {julian_day}: {detail}. The date is likely outside the range covered by the loaded ephemeris data."
            ),
            Self::OptionalPointOmitted {
                point,
                julian_day,
                detail,
            } => write!(
                f,
                "Optional point {point} omitted at JD {julian_day}: {detail}"
            ),
            Self::UnsupportedCapability { operation, reason } => {
                write!(f, "Unsupported capability: {operation}: {reason}")
            }
            Self::BackendFailure(msg) => write!(f, "Ephemeris backend failure: {msg}"),
            Self::NetworkError(msg) => write!(f, "{msg}"),
            Self::IoError { message, .. } => write!(f, "{message}"),
        }
    }
}

impl std::error::Error for KerykeionError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::ApplicationWithCause { cause, .. }
            | Self::InvalidConfigurationWithCause { cause, .. } => Some(cause.as_ref()),
            Self::Callback(error) => Some(error.original()),
            Self::InvalidValue(InvalidValueError { source, .. })
            | Self::IoError {
                cause: IoCause { source, .. },
                ..
            } => source
                .as_deref()
                .map(|source| source as &(dyn std::error::Error + 'static)),
            _ => None,
        }
    }
}

/// Convenience alias for fallible operations in this crate.
pub type Result<T> = std::result::Result<T, KerykeionError>;

/// Preserve the clean first-error display independently of input storage.
/// Frontends retain the complete nonempty list for their detailed presentation;
/// an externally constructed empty carrier receives the existing safe fallback.
fn model_error_display<I>(
    f: &mut fmt::Formatter<'_>,
    errors: &[ModelFieldError<I>],
) -> fmt::Result {
    if let Some(first) = errors.first() {
        let location = first.location_text();
        if !location.is_empty() {
            write!(f, "{location}: ")?;
        }
        f.write_str(&first.message)
    } else {
        f.write_str("model validation failed without field errors")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_timezone_uses_source_repr_and_keeps_key_variant() {
        let error = KerykeionError::UnknownTimezone("Missing/Zone".to_owned());
        assert_eq!(
            error.to_string(),
            "Unknown timezone: 'Missing/Zone'. Use a valid IANA timezone name (e.g. 'Europe/Rome', 'America/New_York')."
        );
        assert!(matches!(error, KerykeionError::UnknownTimezone(key) if key == "Missing/Zone"));
    }

    #[test]
    fn user_errors_classified() {
        assert!(KerykeionError::UnknownTimezone("X".into()).is_user_error());
        assert!(KerykeionError::SamplingLimit("ceiling".into()).is_user_error());
        assert!(!KerykeionError::BackendFailure("boom".into()).is_user_error());
        assert!(!KerykeionError::InternalError("missing".into()).is_user_error());
    }

    #[test]
    fn messages_mention_setting_and_value() {
        let err = KerykeionError::UnknownValue {
            setting: "house system",
            value: "Z".into(),
        };
        assert_eq!(err.to_string(), "'Z' is not a valid house system!");
    }

    /// Neutral ordinary leaves preserve their owned native source while clones
    /// compare observable metadata and keep the public error Send + Sync.
    #[test]
    fn callback_source_identity_survives_clone() {
        let error = KerykeionError::from_callback(
            CallbackKind::Interrupted,
            "Cancelled by the caller".into(),
            std::io::Error::other("original callback failure"),
        );
        let cloned = error.clone();
        let (KerykeionError::Callback(error), KerykeionError::Callback(cloned)) = (error, cloned)
        else {
            panic!("expected a callback failure");
        };
        assert_eq!(error.kind(), CallbackKind::Interrupted);
        assert!(std::ptr::eq(error.original(), cloned.original()));
        assert!(error.original().is::<std::io::Error>());
    }

    #[test]
    fn iso_fields_retain_application_class_and_explicit_parser_cause() {
        use std::error::Error;

        let cases = [
            ("bad", "Invalid isoformat string: 'bad'"),
            ("2023-13-01", "month must be in 1..12"),
        ];
        let failures: Vec<_> = cases
            .into_iter()
            .map(|(input, detail)| {
                let error = crate::foundation::time::parse_iso_utc_fields(input).unwrap_err();
                (input, detail, error)
            })
            .collect();
        assert!(
            failures.iter().all(|(_, _, error)| {
                error.kind() == crate::foundation::error::ErrorKind::Application
            }),
            "{failures:?}"
        );
        for (input, detail, error) in failures {
            assert_eq!(
                error.to_string(),
                format!(
                    "Invalid ISO UTC timestamp '{input}': {detail}. Expected an ISO 8601 \
                     datetime such as '2023-06-15T14:30:00Z'."
                )
            );
            assert!(error.is_user_error());
            let cause = error
                .source()
                .expect("the source raise-from keeps an explicit parser cause")
                .downcast_ref::<KerykeionError>()
                .expect("the native cause retains its existing neutral error carrier");
            assert_eq!(
                cause.kind(),
                crate::foundation::error::ErrorKind::InvalidValue
            );
            assert_eq!(cause.to_string(), detail);
            assert!(
                cause.source().is_some(),
                "the original parser owner survives"
            );
        }
        // The existing projected helper still owns its legacy UTC-capacity
        // refusal. That synthetic projection is not a Source parser ValueError.
        let capacity =
            crate::foundation::time::parse_iso_utc_moment("0001-01-01T00:00:00+01:00").unwrap_err();
        assert!(matches!(capacity, KerykeionError::InvalidConfiguration(_)));

        assert!(capacity.source().is_none());
    }
}
