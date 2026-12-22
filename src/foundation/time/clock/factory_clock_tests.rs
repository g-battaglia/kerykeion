//! Verify the public generic factory policy without a host clock or TZif file.
use std::cell::RefCell;

use super::{ClockObjects, FactoryClockObjects, current, fill_birth};

#[derive(Default)]
struct ScriptedFactory {
    calls: RefCell<Vec<String>>,
    fail_at: Option<&'static str>,
    missing_offset: bool,
}

impl ScriptedFactory {
    fn observe(&self, operation: &str, value: &str) -> Result<String, &'static str> {
        self.calls.borrow_mut().push(operation.into());
        if self.fail_at == Some(operation) {
            return Err("clock fixture refused");
        }
        Ok(value.into())
    }

    fn expect_calls(&self, expected: &[&str]) {
        assert_eq!(self.calls.take(), expected);
    }
}

impl ClockObjects for ScriptedFactory {
    type Value = String;
    type Error = &'static str;

    fn clock(&self) -> Result<String, Self::Error> {
        self.observe("clock", "captured clock")
    }

    fn utc(&self) -> Result<String, Self::Error> {
        self.observe("utc", "UTC")
    }

    fn now(&self, clock: String, zone: Option<String>) -> Result<String, Self::Error> {
        assert_eq!(clock, "captured clock");
        match zone.as_deref() {
            Some("UTC") => self.observe("now in UTC", "UTC instant"),
            None => self.observe("now without zone", "local instant"),
            other => panic!("unexpected clock zone {other:?}"),
        }
    }

    fn truth(&self, value: &String) -> Result<bool, Self::Error> {
        self.observe("truth", "")?;
        Ok(!value.is_empty())
    }

    fn is_none(&self, value: &String) -> bool {
        value == "none"
    }

    fn none(&self) -> String {
        self.calls.borrow_mut().push("none".into());
        "none".into()
    }
}

impl FactoryClockObjects for ScriptedFactory {
    fn converter(&self, instant: &String) -> Result<String, Self::Error> {
        assert_eq!(instant, "UTC instant");
        self.observe("converter", "captured converter")
    }

    fn resolver(&self) -> Result<String, Self::Error> {
        self.observe("resolver", "captured resolver")
    }

    fn location_key(&self, location: &String) -> Result<String, Self::Error> {
        assert_eq!(location, "resolved location");
        self.observe("location key", "zone key")
    }

    fn resolve(&self, resolver: String, key: &String) -> Result<String, Self::Error> {
        assert_eq!(resolver, "captured resolver");
        assert_eq!(key, "zone key");
        self.observe("resolve", "resolved zone")
    }

    fn convert(&self, converter: String, zone: String) -> Result<String, Self::Error> {
        assert_eq!(converter, "captured converter");
        assert_eq!(zone, "resolved zone");
        self.observe("convert", "projected instant")
    }

    fn field(&self, moment: &String, name: &str) -> Result<String, Self::Error> {
        assert_eq!(moment, "projected instant");
        self.observe(name, &format!("projected {name}"))
    }

    fn offset(&self, moment: &String) -> Result<String, Self::Error> {
        assert_eq!(moment, "projected instant");
        let value = if self.missing_offset {
            "none"
        } else {
            "raw offset"
        };
        self.observe("offset", value)
    }

    fn rounder(&self) -> Result<String, Self::Error> {
        self.observe("rounder", "captured rounder")
    }

    fn seconds(&self, offset: &String) -> Result<String, Self::Error> {
        assert_eq!(offset, "raw offset");
        self.observe("seconds", "fractional seconds")
    }

    fn round(&self, rounder: String, seconds: String) -> Result<String, Self::Error> {
        assert_eq!(rounder, "captured rounder");
        assert_eq!(seconds, "fractional seconds");
        self.observe("round", "whole seconds")
    }
}

#[test]
fn fill_birth_reads_only_missing_fields_from_one_converted_clock() {
    let factory = ScriptedFactory::default();
    let location = "resolved location".to_owned();
    let all = ["1992", "03", "09", "02", "30", "00"].map(str::to_owned);
    let present = fill_birth(&factory, &location, &all).unwrap();
    assert_eq!(present, ["1992", "03", "09", "02", "30", "00", "none"]);
    factory.expect_calls(&["none"]);

    let missing = ["1992", "none", "09", "02", "30", "none"].map(str::to_owned);
    let filled = fill_birth(&factory, &location, &missing).unwrap();
    assert_eq!(
        filled,
        [
            "1992",
            "projected month",
            "09",
            "02",
            "30",
            "projected second",
            "projected instant",
        ]
    );
    factory.expect_calls(&[
        "clock",
        "utc",
        "now in UTC",
        "converter",
        "resolver",
        "location key",
        "resolve",
        "convert",
        "month",
        "second",
    ]);

    let failure = ScriptedFactory {
        fail_at: Some("month"),
        ..ScriptedFactory::default()
    };
    assert_eq!(
        fill_birth(&failure, &location, &missing),
        Err("clock fixture refused")
    );
    failure.expect_calls(&[
        "clock",
        "utc",
        "now in UTC",
        "converter",
        "resolver",
        "location key",
        "resolve",
        "convert",
        "month",
    ]);
}

#[test]
fn current_preserves_unzoned_clock_and_raw_offset_metadata() {
    let factory = ScriptedFactory::default();
    let absent = current(&factory, &String::new()).unwrap();
    assert_eq!(absent, ["local instant", "none", "none", "none"]);
    factory.expect_calls(&["truth", "clock", "now without zone", "none", "none", "none"]);

    let key = "zone key".to_owned();
    let zoned = current(&factory, &key).unwrap();
    assert_eq!(
        zoned,
        ["projected instant", "none", "whole seconds", "raw offset"]
    );
    factory.expect_calls(&[
        "truth",
        "clock",
        "utc",
        "now in UTC",
        "converter",
        "resolver",
        "resolve",
        "convert",
        "offset",
        "rounder",
        "seconds",
        "round",
        "none",
    ]);

    let missing = ScriptedFactory {
        missing_offset: true,
        ..ScriptedFactory::default()
    };
    assert_eq!(
        current(&missing, &key).unwrap(),
        ["projected instant", "none", "none", "none"]
    );
    missing.expect_calls(&[
        "truth",
        "clock",
        "utc",
        "now in UTC",
        "converter",
        "resolver",
        "resolve",
        "convert",
        "offset",
        "none",
        "none",
    ]);
}
