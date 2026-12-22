use std::cell::RefCell;
use std::path::PathBuf;
use std::process::Command;

use chrono::{DateTime, NaiveDateTime, Utc};
use kerykeion_core::backend::{
    EngineId, EquatorialPosition, EquatorialRequest, EquatorialService, RiseSetEvents,
    RiseSetService, TwilightKind, TwilightService,
};
use kerykeion_core::configuration::settings::BodyId;
use kerykeion_core::foundation::error::{KerykeionError, Result};
use kerykeion_core::foundation::host_timezone::helpers::{
    LocalReading, OffsetReading, TimezoneService, UtcObjects, WallReadings, fixed_reading,
    utc_with_lmt, utc_with_lmt_objects,
};
use kerykeion_core::foundation::host_timezone::{HostTimezoneError, HostTimezonePaths};
use kerykeion_core::sky::sun_times::{
    SunTimesCivilClock, SunTimesFactory, SunTimesServices, localize_clock_with_paths,
    midnight_with_services, resolve_factory_timezone, sun_events_with_services,
    twilight_events_with_services,
};

#[test]
fn environment_timezone_read_retains_order_relative_paths_and_missing_zone_key() {
    const CHILD: &str = "KERYKEION_TZPATH_CONTRACT_CHILD";
    let first = std::env::temp_dir().join("kerykeion-zone-search-placeholder-first");
    let second = std::env::temp_dir().join("kerykeion-zone-search-placeholder-second");
    if std::env::var_os(CHILD).is_some() {
        let paths = HostTimezonePaths::from_environment();
        assert_eq!(paths.directories, [first, second]);
        assert_eq!(paths.ignored_relative, [PathBuf::from("relative")]);
        assert!(paths.package_fallback.is_none());
        assert!(matches!(
            paths.resolve("Scope/Missing-Fixture"),
            Err(HostTimezoneError::NotFound(key)) if key == "Scope/Missing-Fixture"
        ));
        return;
    }
    let path_value = std::env::join_paths([first, PathBuf::from("relative"), second]).unwrap();
    let child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "solar_clock_contracts::environment_timezone_read_retains_order_relative_paths_and_missing_zone_key"])
        .env(CHILD, "1")
        .env("PYTHONTZPATH", path_value)
        .output()
        .unwrap();
    assert!(child.status.success(), "{child:?}");
    assert!(
        String::from_utf8(child.stdout)
            .unwrap()
            .contains("1 passed")
    );
}

struct OffsetZone(&'static str);

impl TimezoneService for OffsetZone {
    fn readings(&self, _: NaiveDateTime) -> Result<WallReadings> {
        panic!("UTC projection never reads a wall");
    }

    fn at_utc(&self, instant: DateTime<Utc>) -> Result<LocalReading> {
        let offset = OffsetReading {
            microseconds: Some(12_345_678),
            name: Some(self.0.into()),
        };
        fixed_reading(instant, offset)
    }

    fn label(&self) -> &str {
        self.0
    }
}

#[test]
fn native_utc_and_fixed_zone_preserve_microseconds_and_lmt_changes_only_lmt() {
    let instant = "2000-01-01T00:00:00.123456Z"
        .parse::<DateTime<Utc>>()
        .unwrap();
    let named = OffsetZone("Custom");
    let fixed = named.at_utc(instant).unwrap();
    assert_eq!(fixed.wall.to_string(), "2000-01-01 00:00:12.469134");
    assert_eq!(fixed.offset.microseconds, Some(12_345_678));
    assert_eq!(fixed.fixed_seconds, None);
    assert_eq!(utc_with_lmt(&named, instant, -1.0).unwrap(), fixed);
    let lmt = utc_with_lmt(&OffsetZone("LMT"), instant, -1.0).unwrap();
    assert_eq!(lmt.wall.to_string(), "1999-12-31 23:56:00.123456");
    assert_eq!(lmt.offset.microseconds, Some(-240_000_000));
    assert_eq!(lmt.fixed_seconds, Some(-240));
    assert_eq!(lmt.fold, 0);
    assert!(matches!(
        fixed_reading(instant, OffsetReading { microseconds: None, name: None }),
        Err(KerykeionError::InvalidType(message)) if message == "timezone must provide a UTC offset"
    ));
}

struct UtcCapture {
    steps: RefCell<Vec<&'static str>>,
    failure: bool,
}

impl UtcObjects for UtcCapture {
    type Item = &'static str;
    type Failure = u32;

    fn utc_convert(
        &self,
        instant: &&str,
        zone: &&str,
    ) -> std::result::Result<Self::Item, Self::Failure> {
        self.steps.borrow_mut().push("convert");
        assert_eq!(*instant, "original instant");
        assert_eq!(*zone, "captured zone");
        Ok("projected")
    }

    fn utc_name(&self, local: &&str) -> std::result::Result<Self::Item, Self::Failure> {
        self.steps.borrow_mut().push("name");
        assert_eq!(*local, "projected");
        Ok("CEST")
    }

    fn utc_text(&self, text: &str) -> Self::Item {
        self.steps.borrow_mut().push("text");
        assert_eq!(text, "LMT");
        "LMT"
    }

    fn utc_ne(
        &self,
        first: &&str,
        second: &&str,
    ) -> std::result::Result<Self::Item, Self::Failure> {
        self.steps.borrow_mut().push("different");
        assert_eq!((*first, *second), ("CEST", "LMT"));
        if self.failure {
            Err(37)
        } else {
            Ok("raw inequality")
        }
    }

    fn utc_truth(&self, value: &&str) -> std::result::Result<bool, Self::Failure> {
        self.steps.borrow_mut().push("truth");
        assert_eq!(*value, "raw inequality");
        Ok(true)
    }

    fn utc_divide(&self, _: &&str, _: i32) -> std::result::Result<Self::Item, Self::Failure> {
        panic!("non-LMT never uses longitude");
    }

    fn utc_multiply(&self, _: &&str, _: i32) -> std::result::Result<Self::Item, Self::Failure> {
        panic!("non-LMT never uses longitude");
    }

    fn utc_round(&self, _: &&str) -> std::result::Result<Self::Item, Self::Failure> {
        panic!("non-LMT never uses longitude");
    }

    fn utc_fixed(&self, _: &&str) -> std::result::Result<Self::Item, Self::Failure> {
        panic!("non-LMT never substitutes a fixed zone");
    }
}

#[test]
fn utc_object_service_captures_text_inequality_and_one_truth_in_order() {
    for failure in [false, true] {
        let service = UtcCapture {
            steps: RefCell::default(),
            failure,
        };
        let outcome = utc_with_lmt_objects(
            &service,
            &"original instant",
            &"captured zone",
            &"longitude",
        );
        let mut expected = vec!["convert", "name", "text", "different"];
        if failure {
            assert_eq!(outcome, Err(37_u32));
        } else {
            expected.push("truth");
            assert_eq!(outcome, Ok("projected"));
        }
        assert_eq!(service.steps.into_inner(), expected);
    }
}

#[test]
fn localized_solar_clock_projects_original_civil_date_and_detects_gap() {
    let fixture = super::HostIsoPaths::new();
    let SunTimesCivilClock {
        year,
        month,
        day,
        hour,
        minute,
        second,
        fold,
    } = localize_clock_with_paths(
        kerykeion_core::sky::sun_times::SolarWallClock {
            date: [2023, 10, 29],
            time: [2, 30, 59],
            timezone: "Scope/Zone",
        },
        &fixture.paths,
    )
    .unwrap();
    assert_eq!((year, month, day), (2023, 10, 29));
    assert_eq!((hour, minute, second, fold), (2, 30, 59, true));
    let gap = localize_clock_with_paths(
        kerykeion_core::sky::sun_times::SolarWallClock {
            date: [2023, 3, 26],
            time: [2, 30, 0],
            timezone: "Scope/Zone",
        },
        &fixture.paths,
    )
    .unwrap_err();
    assert!(
        gap.to_string()
            .starts_with("Non-existent local time 2023-03-26 02:30:00")
    );
    assert_eq!(
        resolve_factory_timezone("Europe/Rome").unwrap(),
        chrono_tz::Europe::Rome
    );
    assert!(
        resolve_factory_timezone("Scope/Missing-Fixture")
            .unwrap_err()
            .to_string()
            .starts_with("Unknown timezone: 'Scope/Missing-Fixture'.")
    );
}

#[derive(Default)]
struct SolarFixture(RefCell<Vec<(&'static str, u64)>>);

impl RiseSetService for SolarFixture {
    fn engine(&self) -> EngineId {
        EngineId::Swiss
    }

    fn rise_set(&self, day: f64, _: BodyId, lat: f64, lng: f64) -> Result<RiseSetEvents> {
        assert_eq!((lat, lng), (41.9, 12.5));
        self.0.borrow_mut().push(("rise/set", day.to_bits()));
        Ok(RiseSetEvents {
            rise_jd: Some(day + 0.25),
            set_jd: Some(day + 0.75),
        })
    }

    fn meridian_transit(&self, day: f64, _: BodyId, lat: f64, lng: f64) -> Result<Option<f64>> {
        assert_eq!((lat, lng), (41.9, 12.5));
        self.0.borrow_mut().push(("transit", day.to_bits()));
        Ok(Some(day + 0.5))
    }
}

impl EquatorialService for SolarFixture {
    fn engine(&self) -> EngineId {
        EngineId::Swiss
    }

    fn equatorial(&self, _: &EquatorialRequest) -> Result<EquatorialPosition> {
        panic!("an ordinary rise/set pair doesn't need polar discrimination");
    }
}

impl TwilightService for SolarFixture {
    fn engine(&self) -> EngineId {
        EngineId::Swiss
    }

    fn twilight_crossing(
        &self,
        day: f64,
        _: TwilightKind,
        rising: bool,
        lat: f64,
        lng: f64,
    ) -> Result<Option<f64>> {
        assert_eq!((lat, lng), (41.9, 12.5));
        self.0
            .borrow_mut()
            .push((if rising { "dawn" } else { "dusk" }, day.to_bits()));
        Ok(None)
    }
}

#[test]
fn solar_public_services_share_captured_host_midnight_and_preserve_missing_crossings() {
    let fixture = super::HostIsoPaths::new();
    let SunTimesServices { paths } = SunTimesServices {
        paths: &fixture.paths,
    };
    assert!(std::ptr::eq(paths, &fixture.paths));
    let settings = SunTimesServices { paths };
    let key = "Scope/Zone";
    let backend = SolarFixture::default();
    let start = midnight_with_services(2023, 1, 2, key, &settings).unwrap();
    // Rome midnight is 23:00 UTC on January 1; Julian day 2459946.5
    // denotes UTC midnight at the start of January 2.
    let expected_day = 2_459_946.5_f64 - 1.0 / 24.0;
    assert_eq!(start.to_bits(), expected_day.to_bits());
    let sun = sun_events_with_services(
        kerykeion_core::sky::sun_times::SunTimesInput {
            date: [2023, 1, 2],
            latitude: 41.9,
            longitude: 12.5,
            timezone: key,
        },
        &backend,
        &settings,
    )
    .unwrap();
    assert_eq!(
        backend.0.take(),
        [("rise/set", start.to_bits()), ("transit", start.to_bits())]
    );
    assert_eq!(
        sun.sunrise.unwrap().to_rfc3339(),
        "2023-01-02T05:00:00.000013+00:00"
    );
    assert_eq!(
        sun.sunset.unwrap().to_rfc3339(),
        "2023-01-02T17:00:00.000013+00:00"
    );
    let twilight = twilight_events_with_services(
        kerykeion_core::sky::sun_times::SunTimesInput {
            date: [2023, 1, 2],
            latitude: 41.9,
            longitude: 12.5,
            timezone: key,
        },
        &backend,
        &settings,
    )
    .unwrap();
    assert_eq!(backend.0.take().len(), 6);
    assert!(twilight.civil_dawn.is_none() && twilight.astronomical_dusk.is_none());
    let complete = SunTimesFactory::from_date_with_services(
        kerykeion_core::sky::sun_times::SunTimesInput {
            date: [2023, 1, 2],
            latitude: 41.9,
            longitude: 12.5,
            timezone: key,
        },
        &backend,
        &settings,
    )
    .unwrap();
    assert_eq!(complete.date, "2023-01-02");
    assert_eq!(complete.timezone, key);
    assert_eq!(complete.day_length, Some(chrono::Duration::hours(12)));
    assert!(complete.civil_dawn.is_none());
    assert_eq!(backend.0.take().len(), 8);
}
