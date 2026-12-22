//! Bounded ISO conversion and naive-UTC preparation policy.
//!
//! Native callers use the datetime field parser directly. The separate `Protocol`
//! entry point is for callers supplying their own parser and error callbacks.

use chrono::{DateTime, NaiveDateTime, Utc};

use crate::foundation::error::{KerykeionError, Result};

/// Fixed source diagnostic prefix, before the untouched input representation.
pub const INVALID_PREFIX: &str = "Invalid ISO UTC timestamp ";
/// Fixed source diagnostic tail after the parser-owned exception detail.
pub const INVALID_SUFFIX: &str = ". Expected an ISO 8601 datetime such as '2023-06-15T14:30:00Z'.";

/// Parser result retaining awareness until the shared naive-UTC decision.
pub(super) enum NativeMoment {
    /// Already aware timestamp, converted to UTC by the existing grammar.
    Aware(DateTime<Utc>),
    /// Offset-free timestamp, awaiting the explicit UTC assumption.
    Naive(NaiveDateTime),
}

/// Host primitives for the source's finite conversion and UTC-assumption flow.
///
/// Captures the parser before input replacement, matches only the supplied
/// conversion exception classes, and captures datetime replacement before UTC.
/// No lookup, lock, snapshot, cache or civil-time algorithm is part of this seam.
pub trait Protocol {
    /// Raw input domain; standalone input is a string, live input is untouched.
    type Input: ?Sized;
    /// Captured parser callable/token.
    type Parser;
    /// Input after the source replacement primitive.
    type Text;
    /// Parsed canonical object/native reading.
    type Moment;
    /// Captured parsed object's replacement callable/token.
    type Replacement;
    /// Captured UTC object/native timezone token.
    type Zone;
    /// Host exception, preserving cause/context in live hosts.
    type Error;
    /// Captured application exception declaration/token.
    type ErrorClass;
    /// Rendered diagnostic, preserving the host's string domain.
    type Message;
    /// Active handled-error guard, released before returning to the caller.
    type Handler;

    /// Capture datetime.fromisoformat before any input callback.
    fn parser(&self) -> std::result::Result<Self::Parser, Self::Error>;
    /// Call input.replace("Z", "+00:00") without a preceding truth test.
    fn replace(&self, input: &Self::Input) -> std::result::Result<Self::Text, Self::Error>;
    /// Invoke the captured parser with the untouched replacement result.
    fn parse(
        &self,
        parser: Self::Parser,
        text: Self::Text,
    ) -> std::result::Result<Self::Moment, Self::Error>;
    /// Install the caught exception while matching/formatting/constructing.
    fn handling(&self, error: &Self::Error) -> Self::Handler;
    /// Resolve all source exception declarations and perform host matching.
    fn matches(
        &self,
        error: &Self::Error,
        classes: &[&str],
    ) -> std::result::Result<bool, Self::Error>;
    /// Capture the named live application error before diagnostic callbacks.
    fn error_class(&self, name: &str) -> std::result::Result<Self::ErrorClass, Self::Error>;
    /// Render prefix + repr(input) + ": " + format(error, "") + suffix.
    fn message(
        &self,
        input: &Self::Input,
        error: &Self::Error,
        prefix: &str,
        suffix: &str,
    ) -> std::result::Result<Self::Message, Self::Error>;
    /// Construct the captured error and raise with explicit original cause.
    fn invalid(
        &self,
        class: Self::ErrorClass,
        message: Self::Message,
        cause: Self::Error,
    ) -> Self::Error;
    /// Attach the caught handler context to failed matching/formatting calls.
    fn caught(&self, error: Self::Error, context: &Self::Error) -> Self::Error;
    /// Test parsed.tzinfo is None, without timezone truth/coercion.
    fn is_naive(&self, moment: &Self::Moment) -> std::result::Result<bool, Self::Error>;
    /// Capture parsed.replace before looking up timezone.utc.
    fn replacement(
        &self,
        moment: &Self::Moment,
    ) -> std::result::Result<Self::Replacement, Self::Error>;
    /// Capture timezone.utc only for a naive parsed object.
    fn utc(&self) -> std::result::Result<Self::Zone, Self::Error>;
    /// Call the captured replacement with the single tzinfo keyword.
    fn assume_utc(
        &self,
        replacement: Self::Replacement,
        moment: Self::Moment,
        utc: Self::Zone,
    ) -> std::result::Result<Self::Moment, Self::Error>;
}

/// Prepare the source parse/naive-UTC region through the supplied primitives.
///
/// Only capture/replacement/parsing failures enter the three-class conversion
/// handler. tzinfo, replacement capture and UTC callbacks stay outside it and
/// propagate directly. Input/moment units are host civil datetime objects.
///
/// # Errors
///
/// Matching conversion failures become the live application exception with the
/// original cause. All other failures, including BaseException and callbacks
/// during error construction/UTC assumption, retain their host error identity.
pub fn prepare<P: Protocol>(
    host: &P,
    input: &P::Input,
) -> std::result::Result<P::Moment, P::Error> {
    let conversion = (|| {
        let parser = host.parser()?;
        let text = host.replace(input)?;
        host.parse(parser, text)
    })();
    let moment = match conversion {
        Ok(moment) => moment,
        Err(error) => {
            let _handler = host.handling(&error);
            let wrapped = (|| {
                if !host.matches(&error, &["ValueError", "TypeError", "AttributeError"])? {
                    return Ok(None);
                }
                let class = host.error_class("KerykeionException")?;
                let message = host.message(input, &error, INVALID_PREFIX, INVALID_SUFFIX)?;
                Ok(Some((class, message)))
            })()
            .map_err(|failed| host.caught(failed, &error))?;
            return Err(match wrapped {
                Some((class, message)) => host.invalid(class, message, error),
                None => error,
            });
        }
    };
    if host.is_naive(&moment)? {
        let replacement = host.replacement(&moment)?;
        let utc = host.utc()?;
        host.assume_utc(replacement, moment, utc)
    } else {
        Ok(moment)
    }
}

/// Format the diagnostic from the single parser pass, using the text it saw.
fn parser_detail(text: &str, diagnostic: super::IsoParseDiagnostic) -> String {
    use super::IsoParseDiagnostic as Issue;
    match diagnostic {
        Issue::Syntax => format!(
            "Invalid isoformat string: {}",
            crate::foundation::utilities::python_repr_str(text)
        ),
        Issue::Month => "month must be in 1..12".to_owned(),
        Issue::Year(year) => format!("year {year} is out of range"),
        Issue::Day => "day is out of range for month".to_owned(),
        Issue::Hour => "hour must be in 0..23".to_owned(),
        Issue::Minute => "minute must be in 0..59".to_owned(),
        Issue::Second => "second must be in 0..59".to_owned(),
        Issue::Civil(detail) => detail.to_string(),
        Issue::EndOfDay => "minute, second, and microsecond must be 0 when hour is 24".to_owned(),
        Issue::Offset(value) => format!(
            "offset must be a timedelta strictly between -timedelta(hours=24) \
             and timedelta(hours=24), not {}.",
            super::iso_timedelta_repr(value)
        ),
        Issue::Unclassified => "cannot parse as ISO 8601".to_owned(),
    }
}

/// Quote the original input, not the normalized text in the parser detail.
fn invalid_timestamp(input: &str, detail: &str) -> String {
    format!(
        "{INVALID_PREFIX}{}: {detail}{INVALID_SUFFIX}",
        crate::foundation::utilities::python_repr_str(input)
    )
}

/// Project a checked timestamp to UTC, treating an absent offset as zero.
pub(super) fn native(value: &str) -> Result<DateTime<Utc>> {
    let text = value.replace('Z', "+00:00");
    match super::parse_iso_native(&text) {
        Ok(NativeMoment::Aware(moment)) => Ok(moment),
        Ok(NativeMoment::Naive(moment)) => Ok(moment.and_utc()),
        Err((_, diagnostic)) => Err(KerykeionError::InvalidConfiguration(invalid_timestamp(
            value,
            &parser_detail(&text, diagnostic),
        ))),
    }
}

/// Keep civil fields and offset microseconds until the caller resolves the zone.
/// A failed parse retains both the public detail and the original native cause.
pub(super) fn native_fields(value: &str) -> Result<super::IsoDisplayMoment> {
    let text = value.replace('Z', "+00:00");
    let mut fields =
        super::parse_iso_display_diagnostic(&text, super::IsoDisplayProfile::Python312).map_err(
            |(cause, diagnostic)| {
                let detail = parser_detail(&text, diagnostic);
                KerykeionError::ApplicationWithCause {
                    message: invalid_timestamp(value, &detail),
                    cause: Box::new(KerykeionError::value_error_with_source(detail, cause)),
                }
            },
        )?;
    fields.offset_microseconds.get_or_insert(0);
    Ok(fields)
}

/// Admit a display timestamp through the same parser with an explicit
/// ValueError leaf. The diagnostic and backing error come from that one parse.
pub(super) fn display_fields(
    value: &str,
    profile: super::IsoDisplayProfile,
) -> Result<super::IsoDisplayMoment> {
    display_fields_with_civil_error(value, profile).map_err(|(error, _)| error)
}

/// Preserve the already checked component alongside the unchanged parser error.
/// Only application wrappers consume this metadata; standalone primitive errors
/// and the selected ISO grammar keep their existing behavior.
pub(super) fn display_fields_with_civil_error(
    value: &str,
    profile: super::IsoDisplayProfile,
) -> super::CivilIsoResult<super::IsoDisplayMoment> {
    super::parse_iso_display_diagnostic(value, profile).map_err(|(cause, diagnostic)| {
        let detail = match diagnostic {
            super::IsoParseDiagnostic::Civil(detail) => Some(detail),
            _ => None,
        };
        let error =
            KerykeionError::value_error_with_source(parser_detail(value, diagnostic), cause);
        (error, detail)
    })
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    /// Deterministic host, exposing only policy stages rather than parser grammar.
    struct Trace {
        events: RefCell<Vec<String>>,
        fail: &'static str,
        naive: bool,
        matching: bool,
    }

    impl Trace {
        /// Record one callback and optionally return the exact stage error.
        fn stage<T>(&self, name: &str, value: T) -> std::result::Result<T, String> {
            self.events.borrow_mut().push(name.to_owned());
            if name == self.fail
                || (name == "parse" && matches!(self.fail, "matches" | "class" | "message"))
            {
                Err(name.to_owned())
            } else {
                Ok(value)
            }
        }
    }

    impl Protocol for Trace {
        type Input = str;
        type Parser = ();
        type Text = ();
        type Moment = ();
        type Replacement = ();
        type Zone = ();
        type Error = String;
        type ErrorClass = ();
        type Message = ();
        type Handler = ();
        fn parser(&self) -> std::result::Result<(), String> {
            self.stage("parser", ())
        }
        fn replace(&self, _: &str) -> std::result::Result<(), String> {
            self.stage("replace", ())
        }
        fn parse(&self, (): (), (): ()) -> std::result::Result<(), String> {
            self.stage("parse", ())
        }
        fn handling(&self, _: &String) {
            self.events.borrow_mut().push("handling".to_owned());
        }
        fn matches(&self, _: &String, classes: &[&str]) -> std::result::Result<bool, String> {
            assert_eq!(classes, ["ValueError", "TypeError", "AttributeError"]);
            self.stage("matches", self.matching)
        }
        fn error_class(&self, name: &str) -> std::result::Result<(), String> {
            assert_eq!(name, "KerykeionException");
            self.stage("class", ())
        }
        fn message(
            &self,
            _: &str,
            _: &String,
            prefix: &str,
            suffix: &str,
        ) -> std::result::Result<(), String> {
            assert_eq!(prefix, INVALID_PREFIX);
            assert_eq!(suffix, INVALID_SUFFIX);
            self.stage("message", ())
        }
        fn invalid(&self, (): (), (): (), cause: String) -> String {
            self.events.borrow_mut().push("invalid".to_owned());
            format!("wrapped:{cause}")
        }
        fn caught(&self, failed: String, context: &String) -> String {
            format!("{failed} context:{context}")
        }
        fn is_naive(&self, _: &()) -> std::result::Result<bool, String> {
            self.stage("tzinfo", self.naive)
        }
        fn replacement(&self, _: &()) -> std::result::Result<(), String> {
            self.stage("replacement", ())
        }
        fn utc(&self) -> std::result::Result<(), String> {
            self.stage("utc", ())
        }
        fn assume_utc(&self, (): (), (): (), (): ()) -> std::result::Result<(), String> {
            self.stage("assume", ())
        }
    }

    /// Create an independent synthetic host without global state.
    fn host(fail: &'static str, naive: bool, matching: bool) -> Trace {
        Trace {
            events: RefCell::new(Vec::new()),
            fail,
            naive,
            matching,
        }
    }

    #[test]
    fn captured_parser_and_naive_replacer_have_source_order() {
        let trace = host("", true, true);
        prepare(&trace, "raw").unwrap();
        assert_eq!(
            *trace.events.borrow(),
            [
                "parser",
                "replace",
                "parse",
                "tzinfo",
                "replacement",
                "utc",
                "assume"
            ]
        );
    }

    #[test]
    fn aware_object_never_reads_utc_or_replace() {
        let trace = host("", false, true);
        prepare(&trace, "raw").unwrap();
        assert_eq!(
            *trace.events.borrow(),
            ["parser", "replace", "parse", "tzinfo"]
        );
    }

    #[test]
    fn three_conversion_stages_share_the_exact_handler() {
        for failed in ["parser", "replace", "parse"] {
            let trace = host(failed, true, true);
            assert_eq!(prepare(&trace, "raw"), Err(format!("wrapped:{failed}")));
            assert_eq!(
                &trace.events.borrow()[trace.events.borrow().len() - 5..],
                ["handling", "matches", "class", "message", "invalid"]
            );
        }
    }

    #[test]
    fn unmatched_and_naive_callback_errors_remain_raw() {
        let trace = host("parse", true, false);
        assert_eq!(prepare(&trace, "raw"), Err("parse".to_owned()));
        assert_eq!(
            *trace.events.borrow(),
            ["parser", "replace", "parse", "handling", "matches"]
        );
        for failed in ["tzinfo", "replacement", "utc", "assume"] {
            let trace = host(failed, true, true);
            assert_eq!(prepare(&trace, "raw"), Err(failed.to_owned()));
            assert!(!trace.events.borrow().contains(&"handling".to_owned()));
        }
    }

    #[test]
    fn formatter_and_exception_declaration_failures_keep_handler_context() {
        for failed in ["matches", "class", "message"] {
            let trace = host(failed, true, true);
            assert_eq!(
                prepare(&trace, "raw"),
                Err(format!("{failed} context:parse"))
            );
            assert!(!trace.events.borrow().contains(&"invalid".to_owned()));
        }
    }
}
