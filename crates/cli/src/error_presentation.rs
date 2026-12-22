//! Clean error messages and uncaught CLI presentation over current services.
//!
//! Classification stays with the shared error owner. Streams, traceback,
//! filesystem descriptor operations and object formatting are adapter primitives.

/// Original hint shared by live and standalone unexpected-error presentation.
const RERUN_HINT: &str = "kerykeion: rerun with --traceback to see the full error.\n";

/// Original clean first-validation-error prefix, shared by native/live output.
const INVALID_INPUT_AT: &str = "invalid input at ";

/// Format the field path and native admission message without runtime-specific
/// validation URLs, Python input representations or dependency error layouts.
pub(crate) fn native_model_validation(location: &str, message: &str) -> String {
    format!("{INVALID_INPUT_AT}{location}: {message}")
}

/// Render all admitted field errors for explicit verbose CLI diagnostics.
pub(crate) fn native_model_validation_errors(
    model: &str,
    errors: &[kerykeion_core::foundation::error::ModelFieldError],
) -> String {
    validation_errors(model, errors)
}

/// Render raw-field failures without converting or exposing original inputs.
pub(crate) fn native_raw_model_validation_errors(
    model: &str,
    errors: &[kerykeion_core::foundation::error::ModelFieldError<
        kerykeion_core::foundation::json::Value,
    >],
) -> String {
    validation_errors(model, errors)
}

fn validation_errors<I>(
    model: &str,
    errors: &[kerykeion_core::foundation::error::ModelFieldError<I>],
) -> String {
    let mut text = format!("invalid {model}");
    for error in errors {
        text.push('\n');
        text.push_str(&native_model_validation(
            &error.location_text(),
            &error.message,
        ));
    }
    text
}

/// Present an already classified native unexpected exception's class and message.
/// The parsed flag selects the same rerun hint as the live owner. This service
/// has no interpreter traceback frames and does not invent source paths or stack
/// entries; the physical traceback representation remains a separate contract.
pub(crate) fn native_unexpected(exception: &str, traceback: bool) -> String {
    let mut message = format!("{exception}\n");
    if rerun_hint::<std::convert::Infallible>(true, || Ok(traceback))
        .unwrap_or_else(|never| match never {})
    {
        message.push_str(RERUN_HINT);
    }
    message
}

/// Render explicitly retained application causes, oldest visible exception first.
/// Only ApplicationWithCause links are traversed: backing StdError sources never
/// become explicit application causes. The diagnostic name comes from the shared error owner. Unknown classes stay
/// unlabelled rather than being inferred from their message. No physical frames,
/// stream writes or exit-role decisions are introduced by this formatting step.
pub(crate) fn native_application_chain(
    error: &kerykeion_core::foundation::error::KerykeionError,
) -> String {
    use kerykeion_core::foundation::error::KerykeionError;
    let mut visible = vec![error];
    let mut current = error;
    while let KerykeionError::ApplicationWithCause { cause, .. } = current {
        current = cause;
        visible.push(current);
    }
    visible.reverse();
    let mut text = String::new();
    for (index, current) in visible.iter().enumerate() {
        if index != 0 {
            text.push_str(
                "\n\nThe above exception was the direct cause of the following exception:\n\n",
            );
        }
        if let KerykeionError::ModelValidationErrors { model, errors } = current {
            text.push_str(&native_model_validation_errors(model, errors));
        } else if let KerykeionError::ModelValidationRawErrors { model, errors } = current {
            text.push_str(&native_raw_model_validation_errors(model, errors));
        } else {
            let message = current.to_string();
            if let Some(class) = crate::error_categories::diagnostic_label(current) {
                text.push_str(class);
                if !message.is_empty() {
                    text.push_str(": ");
                }
            }
            text.push_str(&message);
        }
    }
    text
}

/// Decide traceback presentation, preserving lazy unexpected-code evaluation.
pub fn show_traceback<E>(
    enabled: bool,
    unexpected: impl FnOnce() -> Result<bool, E>,
) -> Result<bool, E> {
    if enabled { Ok(true) } else { unexpected() }
}
/// Decide the rerun hint, preserving lazy current flag evaluation.
pub fn rerun_hint<E>(
    unexpected: bool,
    enabled: impl FnOnce() -> Result<bool, E>,
) -> Result<bool, E> {
    if unexpected {
        Ok(!enabled()?)
    } else {
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn validation_diagnostics_retain_native_field_and_message() {
        let error = kerykeion_core::foundation::error::ModelFieldError {
            location: vec![
                kerykeion_core::foundation::error::ModelErrorLocation::Field("name".into()),
            ],
            code: "missing",
            message: "Field required".into(),
            input: serde_json::Value::Null,
            ordered_input: None,
            context: None,
        };
        assert_eq!(
            super::native_model_validation_errors("Subject", &[error]),
            "invalid Subject\ninvalid input at name: Field required"
        );
    }
}
