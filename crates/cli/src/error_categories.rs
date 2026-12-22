//! Typed native CLI error classification and stable exit roles.

/// Stable CLI exit roles, independent of a vendor or interpreter error type.
#[derive(Clone, Copy)]
pub enum Role {
    /// Unclassified error.
    Unexpected,
    /// Invalid input.
    InvalidInput,
    /// Application failure.
    Application,
    /// Backend or coverage failure.
    Ephemeris,
    /// Network lookup failure.
    Network,
    /// Requested sampling ceiling.
    Sampling,
}
impl Role {
    /// Public numeric exit value shared by live and standalone consumers.
    pub const fn code(self) -> i32 {
        match self {
            Self::Unexpected => 1,
            Self::InvalidInput => 4,
            Self::Application => 5,
            Self::Ephemeris => 6,
            Self::Network => crate::EXIT_NETWORK,
            Self::Sampling => crate::EXIT_SAMPLING_LIMIT,
        }
    }
}

/// The same failure can be reported by a command or a native constructor.
#[derive(Clone, Copy)]
pub(crate) enum Boundary {
    Command,
    Constructor,
}

/// Classify a failure once, before the terminal presentation chooses its text.
pub(crate) fn role_for(error: &kerykeion_core::KerykeionError, boundary: Boundary) -> Role {
    use kerykeion_core::foundation::error::{CallbackKind, ErrorKind};

    let command = matches!(boundary, Boundary::Command);
    match error.kind() {
        ErrorKind::Application => Role::Application,
        ErrorKind::Callback if error.callback_kind() == Some(CallbackKind::InvalidValue) => {
            Role::InvalidInput
        }
        ErrorKind::InvalidValue
        | ErrorKind::InvalidConfiguration
        | ErrorKind::UnknownKey
        | ErrorKind::InvalidType
        | ErrorKind::ModelValidation => Role::InvalidInput,
        ErrorKind::CivilRange
        | ErrorKind::Timezone(_)
        | ErrorKind::EmptySelection
        | ErrorKind::InvalidCoordinates
        | ErrorKind::Io(_)
            if command =>
        {
            Role::InvalidInput
        }
        ErrorKind::SamplingLimit if command => Role::Sampling,
        ErrorKind::RequiredCalculation
        | ErrorKind::OptionalCalculation
        | ErrorKind::Unsupported
            if command =>
        {
            Role::Ephemeris
        }
        ErrorKind::Backend => Role::Ephemeris,
        ErrorKind::Unsupported => Role::Application,
        ErrorKind::Network if command => Role::Network,
        ErrorKind::CivilRange
        | ErrorKind::Timezone(_)
        | ErrorKind::EmptySelection
        | ErrorKind::InvalidCoordinates
        | ErrorKind::Io(_)
        | ErrorKind::SamplingLimit
        | ErrorKind::RequiredCalculation
        | ErrorKind::OptionalCalculation
        | ErrorKind::Network
        | ErrorKind::MissingIndex
        | ErrorKind::Internal
        | ErrorKind::OperationFailed
        | ErrorKind::OutOfRange
        | ErrorKind::MissingField
        | ErrorKind::Callback => Role::Unexpected,
    }
}

/// Classify a failure from the native model or subject constructor.
pub(crate) fn native_constructor_role(error: &kerykeion_core::KerykeionError) -> Role {
    role_for(error, Boundary::Constructor)
}

/// Labels used in terminal traceback output, derived from checked error data.
pub(crate) fn diagnostic_label(error: &kerykeion_core::KerykeionError) -> Option<&'static str> {
    use kerykeion_core::KerykeionError;
    use kerykeion_core::foundation::error::{CallbackKind, ErrorKind};
    match error.kind() {
        ErrorKind::Application => Some("KerykeionException"),
        ErrorKind::ModelValidation
            if matches!(
                error,
                KerykeionError::ModelValidationErrors { .. }
                    | KerykeionError::ModelValidationRawErrors { .. }
            ) =>
        {
            Some("ValidationError")
        }
        ErrorKind::InvalidValue => Some("ValueError"),
        ErrorKind::InvalidType => Some("TypeError"),
        ErrorKind::OperationFailed => Some("RuntimeError"),
        ErrorKind::OutOfRange => Some("OverflowError"),
        ErrorKind::MissingField => Some("AttributeError"),
        ErrorKind::MissingIndex => Some("IndexError"),
        ErrorKind::Callback => error.callback_kind().map(|kind| match kind {
            CallbackKind::Interrupted => "BaseException",
            CallbackKind::InvalidValue => "ValueError",
            CallbackKind::InvalidType => "TypeError",
            CallbackKind::OutOfRange => "OverflowError",
            CallbackKind::MissingField => "AttributeError",
            CallbackKind::Failed => "RuntimeError",
        }),
        _ => None,
    }
}
