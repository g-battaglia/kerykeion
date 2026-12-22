//! Source timezone-constructor error policy, independent of lookup/cache IO.
//!
//! The native key resolver and live canonical constructor retain their existing
//! data domains. This service owns only the accepted error boundary and message.

use chrono_tz::Tz;

use crate::foundation::error::{KerykeionError, Result};

/// Source prefix before the raw key's representation.
pub const UNKNOWN_PREFIX: &str = "Unknown timezone: ";
/// Source guidance after the raw key's representation.
pub const UNKNOWN_SUFFIX: &str =
    ". Use a valid IANA timezone name (e.g. 'Europe/Rome', 'America/New_York').";

/// Compose the diagnostic from one already-rendered key without another formatter.
pub fn diagnostic(representation: &str) -> String {
    format!("{UNKNOWN_PREFIX}{representation}{UNKNOWN_SUFFIX}")
}

/// Constructor and exception primitives for the finite timezone error boundary.
///
/// Opaque inputs/values stay unchanged. No host-data reader, timezone algorithm,
/// native cache or canonical-constructor replacement is selected by this seam.
pub trait Protocol {
    /// Raw key domain, str for the native key resolver.
    type Input: ?Sized;
    /// Constructed timezone in the host's existing canonical type.
    type Zone;
    /// Original constructor/callback error.
    type Error;
    /// Active handled-exception guard.
    type Handler;
    /// Captured application exception declaration.
    type Class;
    /// Diagnostic in the host's string domain.
    type Message;
    /// Invoke the existing constructor/key parser with the raw key.
    fn construct(&self, key: &Self::Input) -> std::result::Result<Self::Zone, Self::Error>;
    /// Install the original handler while matching/formatting/constructing.
    fn handling(&self, error: &Self::Error) -> Self::Handler;
    /// Resolve the complete supplied exception tuple and perform matching.
    fn matches(
        &self,
        error: &Self::Error,
        classes: &[&str],
    ) -> std::result::Result<bool, Self::Error>;
    /// Capture the named application class before key representation callbacks.
    fn class(&self, name: &str) -> std::result::Result<Self::Class, Self::Error>;
    /// Render prefix + repr(key) + suffix, without formatting the cause.
    fn message(
        &self,
        key: &Self::Input,
        prefix: &str,
        suffix: &str,
    ) -> std::result::Result<Self::Message, Self::Error>;
    /// Construct the captured application error with its explicit original cause.
    fn invalid(
        &self,
        class: Self::Class,
        message: Self::Message,
        cause: Self::Error,
    ) -> Self::Error;
    /// Attach handler context to a failed matching/formatting/construction call.
    fn caught(&self, error: Self::Error, context: &Self::Error) -> Self::Error;
}

/// Invoke the existing constructor and wrap only the source's four error classes.
///
/// Constructor order/cache identity remains the host's responsibility. Message
/// representation is opaque and no raw key coercion or fallback lookup occurs.
///
/// # Errors
///
/// Missing-key, value, type and OS errors become the host application error with
/// explicit cause. All other errors and errors during error projection propagate.
pub fn resolve<P: Protocol>(host: &P, key: &P::Input) -> std::result::Result<P::Zone, P::Error> {
    match host.construct(key) {
        Ok(zone) => Ok(zone),
        Err(error) => {
            let _handler = host.handling(&error);
            let projection = (|| {
                if !host.matches(
                    &error,
                    &[
                        "ZoneInfoNotFoundError",
                        "ValueError",
                        "TypeError",
                        "OSError",
                    ],
                )? {
                    return Ok(None);
                }
                let class = host.class("KerykeionException")?;
                let message = host.message(key, UNKNOWN_PREFIX, UNKNOWN_SUFFIX)?;
                Ok(Some((class, message)))
            })()
            .map_err(|failed| host.caught(failed, &error))?;
            Err(match projection {
                Some((class, message)) => host.invalid(class, message, error),
                None => error,
            })
        }
    }
}

/// Resolve a bundled `chrono_tz` key without consulting host timezone files.
/// Keep an unknown key intact so `KerykeionError` can format it on demand.
pub(super) fn native(key: &str) -> Result<Tz> {
    key.parse::<Tz>()
        .map_err(|_| KerykeionError::UnknownTimezone(key.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_constructor_keeps_valid_zone_and_unknown_key_variant() {
        assert_eq!(native("UTC").unwrap(), chrono_tz::UTC);
        let error = native("Missing/Zone").unwrap_err();
        assert!(matches!(&error, KerykeionError::UnknownTimezone(key) if key == "Missing/Zone"));
        assert_eq!(error.to_string(), diagnostic("'Missing/Zone'"));
    }
}
