//! Downstream ISO conversion protocol and callback ordering.

use super::Handler;
use kerykeion_core::foundation::time::iso_local;
use std::cell::RefCell;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum IsoFailure {
    Range,
    InvalidWithRangeCause,
    Projection,
    ProjectionWithRangeContext,
}

#[derive(Clone, Copy)]
enum IsoCase {
    WithOffset,
    WithoutOffset,
    RangeError,
    ProjectionFailure,
}

struct IsoTrace {
    events: RefCell<Vec<&'static str>>,
    case: IsoCase,
}

impl IsoTrace {
    fn record(&self, event: &'static str) {
        self.events.borrow_mut().push(event);
    }
}

impl<'a> iso_local::Protocol for &'a IsoTrace {
    type Input = str;
    type Key = str;
    type Instant = i64;
    type Longitude = f64;
    type Zone = &'static str;
    type Moment = &'static str;
    type Daylight = bool;
    type Offset = Option<i32>;
    type Boolean = &'static str;
    type Duration = i32;
    type RawOffset = Option<f64>;
    type Round = &'static str;
    type Seconds = f64;
    type Error = IsoFailure;
    type Handler = Handler<'a>;
    type Class = &'static str;
    type Message = String;

    fn resolve(&self, key: &Self::Key) -> Result<Self::Zone, Self::Error> {
        assert_eq!(key, "Scope/Zone");
        self.record("resolve");
        Ok("resolved zone")
    }

    fn convert(
        &self,
        instant: &Self::Instant,
        zone: &Self::Zone,
        longitude: &Self::Longitude,
    ) -> Result<Self::Moment, Self::Error> {
        assert_eq!(
            (*instant, *zone, longitude.to_bits()),
            (7, "resolved zone", 12.5_f64.to_bits())
        );
        self.record("convert");
        if matches!(self.case, IsoCase::RangeError | IsoCase::ProjectionFailure) {
            return Err(IsoFailure::Range);
        }
        Ok("local moment")
    }

    fn handling(&self, error: &Self::Error) -> Self::Handler {
        assert_eq!(*error, IsoFailure::Range);
        self.record("enter handler");
        Handler(&self.events)
    }

    fn matches(&self, error: &Self::Error, classes: &[&str]) -> Result<bool, Self::Error> {
        assert_eq!(*error, IsoFailure::Range);
        assert_eq!(classes, ["OverflowError", "OSError"]);
        self.record("matches");
        Ok(true)
    }

    fn class(&self, name: &str) -> Result<Self::Class, Self::Error> {
        assert_eq!(name, "KerykeionException");
        self.record("class");
        Ok("captured class")
    }

    fn message(
        &self,
        input: &Self::Input,
        key: &Self::Key,
        error: &Self::Error,
    ) -> Result<Self::Message, Self::Error> {
        assert_eq!(
            (input, key, *error),
            ("original ISO", "Scope/Zone", IsoFailure::Range)
        );
        self.record("message");
        if matches!(self.case, IsoCase::ProjectionFailure) {
            return Err(IsoFailure::Projection);
        }
        Ok(String::from("range detail"))
    }

    fn invalid(
        &self,
        class: Self::Class,
        message: Self::Message,
        error: Self::Error,
    ) -> Self::Error {
        assert_eq!(
            (class, message.as_str(), error),
            ("captured class", "range detail", IsoFailure::Range)
        );
        self.record("invalid");
        IsoFailure::InvalidWithRangeCause
    }

    fn caught(&self, error: Self::Error, context: &Self::Error) -> Self::Error {
        assert_eq!(
            (error, *context),
            (IsoFailure::Projection, IsoFailure::Range)
        );
        self.record("caught");
        IsoFailure::ProjectionWithRangeContext
    }

    fn boolean(&self) -> Result<Self::Boolean, Self::Error> {
        self.record("boolean");
        Ok("captured boolean")
    }

    fn dst(&self, moment: &Self::Moment) -> Result<Self::Duration, Self::Error> {
        assert_eq!(*moment, "local moment");
        self.record("dst");
        Ok(3600)
    }

    fn daylight(
        &self,
        boolean: Self::Boolean,
        duration: Self::Duration,
    ) -> Result<Self::Daylight, Self::Error> {
        assert_eq!((boolean, duration), ("captured boolean", 3600));
        self.record("daylight");
        Ok(true)
    }

    fn offset(&self, moment: &Self::Moment) -> Result<Self::RawOffset, Self::Error> {
        assert_eq!(*moment, "local moment");
        self.record("offset");
        Ok(matches!(self.case, IsoCase::WithOffset).then_some(5400.25))
    }

    fn is_none(&self, offset: &Self::RawOffset) -> bool {
        self.record("is_none");
        offset.is_none()
    }

    fn absent(&self) -> Self::Offset {
        self.record("absent");
        None
    }

    fn round(&self) -> Result<Self::Round, Self::Error> {
        self.record("round");
        Ok("captured round")
    }

    fn seconds(&self, offset: &Self::RawOffset) -> Result<Self::Seconds, Self::Error> {
        let seconds = offset.expect("seconds must receive the original offset");
        assert_eq!(seconds.to_bits(), 5400.25_f64.to_bits());
        self.record("seconds");
        Ok(seconds)
    }

    fn rounded(
        &self,
        round: Self::Round,
        seconds: Self::Seconds,
    ) -> Result<Self::Offset, Self::Error> {
        assert_eq!(
            (round, seconds.to_bits()),
            ("captured round", 5400.25_f64.to_bits())
        );
        self.record("rounded");
        Ok(Some(5400))
    }
}

#[test]
fn iso_local_protocol_preserves_opaque_inputs_and_optional_offset_order() {
    let common = [
        "resolve", "convert", "boolean", "dst", "daylight", "offset", "is_none",
    ];
    for (case, offset, finishing_events) in [
        (
            IsoCase::WithOffset,
            Some(5400),
            &["round", "seconds", "rounded"][..],
        ),
        (IsoCase::WithoutOffset, None, &["absent"][..]),
    ] {
        let trace = IsoTrace {
            events: RefCell::new(Vec::new()),
            case,
        };
        let result: iso_local::PreparedFor<&IsoTrace> =
            iso_local::prepare(&&trace, "original ISO", "Scope/Zone", &7, &12.5).unwrap();
        assert_eq!(
            (result.zone, result.moment, result.daylight, result.offset),
            ("resolved zone", "local moment", true, offset)
        );
        assert_eq!(
            result.raw_offset.map(f64::to_bits),
            offset.map(|_| 5400.25_f64.to_bits())
        );
        let events = trace.events.into_inner();
        let (initial, optional) = events.split_at(common.len());
        assert_eq!(initial, common);
        assert_eq!(optional, finishing_events);
    }
}

#[test]
fn iso_local_protocol_preserves_callback_error_with_conversion_context() {
    for (case, expected, terminal_callback) in [
        (
            IsoCase::RangeError,
            IsoFailure::InvalidWithRangeCause,
            "invalid",
        ),
        (
            IsoCase::ProjectionFailure,
            IsoFailure::ProjectionWithRangeContext,
            "caught",
        ),
    ] {
        let trace = IsoTrace {
            events: RefCell::new(Vec::new()),
            case,
        };
        let result = iso_local::prepare(&&trace, "original ISO", "Scope/Zone", &7, &12.5);
        assert_eq!(result.err(), Some(expected));
        assert_eq!(
            trace.events.into_inner(),
            [
                "resolve",
                "convert",
                "enter handler",
                "matches",
                "class",
                "message",
                terminal_callback,
                "leave handler"
            ]
        );
    }
}

#[test]
fn host_preparation_data_keeps_the_selected_key_and_native_error() {
    use iso_local::HostPreparationError;
    use kerykeion_core::foundation::host_timezone::HostTimezoneError;
    use std::error::Error;

    let error = HostPreparationError::Data {
        key: "Scope/Zone".into(),
        cause: HostTimezoneError::InvalidData("invalid offset in the selected zone".into()),
    };
    let HostPreparationError::Data { key, .. } = &error else {
        panic!("expected the host conversion-data variant");
    };
    assert_eq!(key, "Scope/Zone");
    let Some(HostTimezoneError::InvalidData(detail)) =
        error.source().and_then(|cause| cause.downcast_ref())
    else {
        panic!("expected the original native timezone error");
    };
    assert_eq!(detail, "invalid offset in the selected zone");
    assert_eq!(error.to_string(), *detail);
}
