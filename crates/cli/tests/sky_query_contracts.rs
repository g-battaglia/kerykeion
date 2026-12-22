//! CLI query callbacks and selected host timezone input at the Core boundary.

use kerykeion_cli::call::cli_sky::{
    attach_tz_offset_with_paths,
    query::{RangeCalls, ZodiacCalls, range, zodiac},
    sky_moment_with_paths,
};
use std::cell::{Cell, RefCell};

include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../tests/support/host_iso_paths.rs"
));

#[test]
fn sky_path_provider_runs_only_for_the_selected_zone_and_fold() {
    let fixture = HostIsoPaths::new();
    let calls = Cell::new(0);
    let paths = || {
        calls.set(calls.get() + 1);
        fixture.paths.clone()
    };
    assert_eq!(
        attach_tz_offset_with_paths("2023-10-29T00:30:00Z", Some("Scope/Zone"), "sky", paths)
            .unwrap(),
        "2023-10-29T00:30:00Z"
    );
    assert_eq!(calls.get(), 0);
    assert_eq!(
        attach_tz_offset_with_paths("2023-10-29T02:30:00", Some("Scope/Zone"), "sky", paths)
            .unwrap(),
        "2023-10-29T02:30:00+02:00"
    );
    assert_eq!(calls.get(), 1);
    let moment = sky_moment_with_paths(
        Some("2023-10-29T00:30:00Z"),
        "sky",
        Some("Scope/Zone"),
        paths,
    )
    .unwrap();
    assert_eq!(moment.isoformat(), "2023-10-29T02:30:00");
    assert!(!moment.is_aware());
    assert_eq!(calls.get(), 2);
    let second = sky_moment_with_paths(
        Some("2023-10-29T01:30:00Z"),
        "sky",
        Some("Scope/Zone"),
        paths,
    )
    .unwrap_err();
    assert!(
        second
            .to_string()
            .contains("the second reading of a DST fall-back")
    );
    assert_eq!(calls.get(), 3);
    let missing = sky_moment_with_paths(None, "sky", Some("Scope/Zone"), paths).unwrap_err();
    assert_eq!(
        missing.to_string(),
        "sky needs --from (an ISO date or datetime)"
    );
    assert_eq!(calls.get(), 3);
}

#[derive(Debug, PartialEq, Eq)]
enum ZodiacFailure {
    Unsupported,
    Transport,
    Invalid(&'static str),
}

#[derive(Default)]
struct ZodiacTrace(RefCell<Vec<&'static str>>);

impl ZodiacCalls for ZodiacTrace {
    type Value = Option<&'static str>;
    type Fields = [Self::Value; 2];
    type Normalizer = &'static str;
    type Error = ZodiacFailure;

    fn mode_fields(&self, mode: &Self::Value) -> Result<Self::Fields, Self::Error> {
        self.0.borrow_mut().push("mode");
        Ok([None, *mode])
    }
    fn absent(&self, value: &Self::Value) -> bool {
        self.0.borrow_mut().push("absent");
        value.is_none()
    }
    fn normalizer(&self) -> Result<Self::Normalizer, Self::Error> {
        self.0.borrow_mut().push("normalizer");
        Ok("captured")
    }
    fn normalize(
        &self,
        normalizer: &Self::Normalizer,
        value: &Self::Value,
    ) -> Result<Self::Value, Self::Error> {
        assert_eq!(*normalizer, "captured");
        self.0.borrow_mut().push("normalize");
        match value {
            Some("tropical") => Ok(Some("Tropical")),
            Some("") => Err(ZodiacFailure::Unsupported),
            Some("transport") => Err(ZodiacFailure::Transport),
            other => panic!("unexpected normalization operand {other:?}"),
        }
    }
    fn assign(&self, fields: &mut Self::Fields, value: Self::Value) -> Result<(), Self::Error> {
        self.0.borrow_mut().push("assign");
        fields[0] = value;
        Ok(())
    }
    fn catches(&self, error: &Self::Error) -> Result<bool, Self::Error> {
        self.0.borrow_mut().push("catches");
        Ok(*error == ZodiacFailure::Unsupported)
    }
    fn handled(
        &self,
        error: &Self::Error,
        body: impl FnOnce() -> Result<Self::Fields, Self::Error>,
    ) -> Result<Self::Fields, Self::Error> {
        assert_eq!(*error, ZodiacFailure::Unsupported);
        self.0.borrow_mut().push("enter");
        let result = body();
        self.0.borrow_mut().push("leave");
        result
    }
    fn invalid(&self, message: &'static str) -> Self::Error {
        self.0.borrow_mut().push("invalid");
        ZodiacFailure::Invalid(message)
    }
}

#[test]
fn zodiac_query_keeps_opaque_values_and_the_narrow_handler_order() {
    let trace = ZodiacTrace::default();
    assert_eq!(
        zodiac(&trace, &[None, Some("Lahiri")]),
        Ok([None, Some("Lahiri")])
    );
    assert_eq!(*trace.0.borrow(), ["mode", "absent"]);
    trace.0.borrow_mut().clear();
    assert_eq!(
        zodiac(&trace, &[Some("tropical"), Some("Lahiri")]),
        Ok([Some("Tropical"), Some("Lahiri")])
    );
    assert_eq!(
        *trace.0.borrow(),
        ["mode", "absent", "normalizer", "normalize", "assign"]
    );
    trace.0.borrow_mut().clear();
    assert_eq!(
        zodiac(&trace, &[Some(""), None]),
        Err(ZodiacFailure::Invalid(
            "--zodiac must be Tropical or Sidereal"
        ))
    );
    assert_eq!(
        *trace.0.borrow(),
        [
            "mode",
            "absent",
            "normalizer",
            "normalize",
            "catches",
            "enter",
            "invalid",
            "leave"
        ]
    );
    trace.0.borrow_mut().clear();
    assert_eq!(
        zodiac(&trace, &[Some("transport"), None]),
        Err(ZodiacFailure::Transport)
    );
    assert_eq!(
        *trace.0.borrow(),
        ["mode", "absent", "normalizer", "normalize", "catches"]
    );
}

#[derive(Default)]
struct RangeTrace(RefCell<Vec<&'static str>>);

impl RangeCalls for RangeTrace {
    type Value = Option<&'static str>;
    type Options = [Self::Value; 2];
    type Lists = [&'static str; 2];
    type Output = [Self::Value; 6];
    type Error = String;

    fn absent(&self, value: &Self::Value) -> bool {
        self.0.borrow_mut().push("absent");
        value.is_none()
    }
    fn refusal(&self, cmd: &Self::Value, suffix: &'static str) -> Self::Error {
        self.0.borrow_mut().push("refusal");
        format!("{}{}", cmd.unwrap(), suffix)
    }
    fn zodiac(
        &self,
        zodiac: &Self::Value,
        mode: &Self::Value,
    ) -> Result<Self::Options, Self::Error> {
        self.0.borrow_mut().push("zodiac");
        Ok([*zodiac, *mode])
    }
    fn pack(
        &self,
        start: &Self::Value,
        end: &Self::Value,
        [zodiac, mode]: Self::Options,
        lists: &Self::Lists,
    ) -> Result<Self::Output, Self::Error> {
        self.0.borrow_mut().push("pack");
        Ok([*start, *end, zodiac, mode, Some(lists[0]), Some(lists[1])])
    }
}

#[test]
fn range_query_refuses_missing_bound_before_packing_original_values() {
    let trace = RangeTrace::default();
    let lists = ["node", "moon"];
    assert_eq!(
        range(
            &trace,
            &[Some("sky"), None, Some("end"), Some("bad zodiac"), None],
            &lists
        ),
        Err("sky needs --from and --to".into())
    );
    assert_eq!(*trace.0.borrow(), ["absent", "refusal"]);
    trace.0.borrow_mut().clear();
    assert_eq!(
        range(
            &trace,
            &[Some("sky"), Some(""), Some("end"), None, Some("user")],
            &lists
        ),
        Ok([
            Some(""),
            Some("end"),
            None,
            Some("user"),
            Some("node"),
            Some("moon")
        ])
    );
    assert_eq!(*trace.0.borrow(), ["absent", "absent", "zodiac", "pack"]);
}
