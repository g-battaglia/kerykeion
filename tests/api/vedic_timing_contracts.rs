use chrono::{DateTime, Utc};
use kerykeion_core::analysis::vedic::enrichment::Diagnostic;
use kerykeion_core::analysis::vedic::{NakshatraPlacement, calculate_nakshatra_with_table};
use kerykeion_core::backend::{
    EngineId, EquatorialPosition, EquatorialRequest, EquatorialService, RiseSetEvents,
    RiseSetService,
};
use kerykeion_core::configuration::settings::BodyId;
use kerykeion_core::foundation::enums::ZodiacType;
use kerykeion_core::foundation::points::MotionState;
use kerykeion_core::foundation::systems::SiderealMode;
use kerykeion_core::sky::planetary_hours::{PlanetaryHoursFactory, PlanetaryHoursSettings};
use kerykeion_core::sky::sun_times::SunTimesServices;
use kerykeion_core::techniques::firdaria::parse_local_anchor_prefix;
use kerykeion_core::techniques::motion::{MotionSettings, classify_motion_with_settings};
use kerykeion_core::{KerykeionError, Result};
use std::cell::RefCell;

#[test]
fn borrowed_nakshatra_table_preserves_selected_name_quarter_wrap_and_dasha_cycle() {
    let table: Vec<_> = (1..=27)
        .map(|index| {
            (
                format!("caller mansion {index}"),
                format!("caller deity {index}"),
            )
        })
        .collect();
    for (degrees, number, pada, lord) in [
        (-0.0, 1, 1, "Ketu"),
        (360.0, 1, 1, "Ketu"),
        (720.0, 1, 1, "Ketu"),
        (14.0, 2, 1, "Venus"),
        (23.5, 2, 4, "Venus"),
        (30.0, 3, 2, "Sun"),
        (121.0, 10, 1, "Ketu"),
        (-5.0, 27, 3, "Mercury"),
        (-1e-300, 27, 4, "Mercury"),
    ] {
        let placement = calculate_nakshatra_with_table(degrees, &table).unwrap();
        let name = table[usize::from(number - 1)].0.as_str();
        assert_eq!(
            placement,
            NakshatraPlacement {
                name,
                number,
                pada,
                lord
            }
        );
        assert!(std::ptr::eq(placement.name, name));
        assert_eq!(
            (placement.number, placement.pada, placement.lord),
            (number, pada, lord)
        );
    }
    let one_row = &table[..1];
    assert_eq!(
        calculate_nakshatra_with_table(0.0, one_row).unwrap().number,
        1
    );
    let missing = calculate_nakshatra_with_table(14.0, one_row).unwrap_err();
    assert_eq!(
        missing.kind(),
        kerykeion_core::foundation::error::ErrorKind::MissingIndex
    );
    assert_eq!(
        missing.to_string(),
        "nakshatra table has no entry at index 1"
    );
    for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let nonfinite = calculate_nakshatra_with_table(value, &[]).unwrap_err();
        assert_eq!(
            nonfinite.kind(),
            kerykeion_core::foundation::error::ErrorKind::InvalidValue
        );
        assert_eq!(nonfinite.to_string(), "sidereal longitude must be finite");
    }
}

#[test]
fn vedic_diagnostic_emits_native_target_level_and_message_once_per_branch() {
    // The application logger is global. A fresh filtered test process keeps
    // this capture independent of other logging tests in the Rust API target.
    const CHILD: &str = "KERYKEION_VEDIC_DIAGNOSTIC_CAPTURE";
    let executable = std::env::current_exe().unwrap();
    if std::env::var_os(CHILD).is_none() {
        let output = std::process::Command::new(executable)
            .args([
                "--exact",
                "vedic_timing_contracts::vedic_diagnostic_emits_native_target_level_and_message_once_per_branch",
                "--nocapture",
            ])
            .env(CHILD, "1")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "child stdout: {}\nchild stderr: {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            String::from_utf8_lossy(&output.stdout)
                .contains("checked native Vedic diagnostic records")
        );
        return;
    }

    struct Capture;
    thread_local! {
        static LOG: RefCell<Vec<(log::Level, String)>> = const { RefCell::new(Vec::new()) };
    }
    impl log::Log for Capture {
        fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
            metadata.target() == "kerykeion_core::subjects::subject"
        }

        fn log(&self, record: &log::Record<'_>) {
            if self.enabled(record.metadata()) {
                LOG.with_borrow_mut(|records| {
                    records.push((record.level(), record.args().to_string()))
                });
            }
        }

        fn flush(&self) {}
    }
    log::set_logger(&Capture).unwrap();
    log::set_max_level(log::LevelFilter::Debug);
    let branches = [
        (Diagnostic::Sidereal { mode: None }, log::Level::Debug),
        (
            Diagnostic::Legacy {
                zodiac: ZodiacType::Tropical,
            },
            log::Level::Warn,
        ),
        (
            Diagnostic::Selected {
                mode: SiderealMode::Lahiri,
                zodiac: ZodiacType::Tropical,
                offset: 23.5,
            },
            log::Level::Info,
        ),
    ];
    for (diagnostic, _) in branches {
        diagnostic.emit();
    }
    let expected = branches.map(|(diagnostic, level)| (level, diagnostic.message()));
    LOG.with_borrow(|records| assert_eq!(records, &expected));
    println!("checked native Vedic diagnostic records");
}

#[test]
fn firdaria_anchor_prefix_keeps_astronomical_year_civil_fields_and_unconverted_suffix() {
    let first =
        parse_local_anchor_prefix("-123456-01-02T12:30:06.75+02:00 ignores suffix").unwrap();
    assert_eq!(first, (-123456, 1, 2, 12.5 + 6.75 / 3600.0, 6.75));
    assert_eq!(
        parse_local_anchor_prefix("0-02-29 06:30Z"),
        Some((0, 2, 29, 6.5, 0.0))
    );
    assert_eq!(parse_local_anchor_prefix("٠-٠٢-٢٩ ٠٦:٣٠Z"), None);
    assert_eq!(
        parse_local_anchor_prefix("7-99-97T00:redo"),
        Some((7, 99, 97, 0.0, 0.0))
    );
    assert_eq!(
        parse_local_anchor_prefix("2000-01-01 06:30:49.trailing"),
        Some((2000, 1, 1, 6.5 + 49.0 / 3600.0, 49.0))
    );
    for unmatched in ["", "+7-01-02", "1234567-01-02", "2000-1-02", "T2000-01-02"] {
        assert_eq!(parse_local_anchor_prefix(unmatched), None, "{unmatched}");
    }
}

#[test]
fn motion_snapshot_applies_strict_slow_boundary_to_the_configured_mean() {
    let settings = MotionSettings {
        mean_daily_motion: Some(2.0),
        stationary_fraction: 0.125,
        slow_fraction: 0.75,
        fast_fraction: 1.5,
        trend_delta_days: 0.1,
    };
    let edge = 1.5_f64;
    let must_not_sample =
        |_| -> Result<Option<f64>> { panic!("ordinary forward speeds must not sample") };
    for (speed, expected) in [
        (f64::from_bits(edge.to_bits() - 1), MotionState::Slow),
        (edge, MotionState::Average),
        (f64::from_bits(edge.to_bits() + 1), MotionState::Average),
    ] {
        assert_eq!(
            classify_motion_with_settings(Some(speed), settings, Some(&must_not_sample)).unwrap(),
            Some(expected),
        );
    }
    let changed = MotionSettings {
        slow_fraction: 1.0,
        ..settings
    };
    assert_eq!(
        classify_motion_with_settings(Some(edge), changed, Some(&must_not_sample)).unwrap(),
        Some(MotionState::Slow),
    );
}

#[derive(Debug, PartialEq)]
enum HorizonRead {
    RiseSet(f64, BodyId, f64, f64),
    Transit(f64, BodyId, f64, f64),
}
struct SunProbe(RefCell<Vec<HorizonRead>>);

impl RiseSetService for SunProbe {
    fn engine(&self) -> EngineId {
        EngineId::Swiss
    }

    fn rise_set(
        &self,
        jd: f64,
        body: BodyId,
        latitude: f64,
        longitude: f64,
    ) -> Result<RiseSetEvents> {
        let mut reads = self.0.borrow_mut();
        let civil_day = reads.len() / 2;
        reads.push(HorizonRead::RiseSet(jd, body, latitude, longitude));
        let rise = 2_451_544.75 + civil_day as f64;
        Ok(RiseSetEvents {
            rise_jd: Some(rise),
            set_jd: Some(rise + 0.5),
        })
    }

    fn meridian_transit(
        &self,
        jd: f64,
        body: BodyId,
        latitude: f64,
        longitude: f64,
    ) -> Result<Option<f64>> {
        self.0
            .borrow_mut()
            .push(HorizonRead::Transit(jd, body, latitude, longitude));
        Ok(None)
    }
}

impl EquatorialService for SunProbe {
    fn engine(&self) -> EngineId {
        EngineId::Swiss
    }

    fn equatorial(&self, _: &EquatorialRequest) -> Result<EquatorialPosition> {
        panic!("two valid horizon pairs need no polar discriminator")
    }
}

#[test]
fn planetary_hours_factory_uses_captured_timezone_and_custom_ruler_table() {
    let fixture = super::HostIsoPaths::new();
    let services = SunTimesServices {
        paths: &fixture.paths,
    };
    let backend = SunProbe(RefCell::new(Vec::new()));
    let settings = PlanetaryHoursSettings {
        chaldean_order: &["Sun", "Mars", "Venus", "Moon"],
        weekday_rulers: &[
            "Saturn", "Saturn", "Saturn", "Saturn", "Saturn", "Sun", "Saturn",
        ],
        hours_per_half: 2,
    };
    let run = |latitude, day, key| {
        PlanetaryHoursFactory::from_datetime_with_services(
            kerykeion_core::sky::planetary_hours::PlanetaryHoursInput {
                site: kerykeion_core::sky::sun_times::SunTimesInput {
                    date: [2000, 1, day],
                    latitude,
                    longitude: 12.5,
                    timezone: key,
                },
                hour: 13,
                minute: 0,
            },
            &backend,
            &services,
            &settings,
        )
    };
    let error = run(91.0, 32, "Scope/Missing").unwrap_err();
    assert_eq!(
        error,
        KerykeionError::InvalidConfiguration(
            "Latitude 91 is out of range; it must be between -90 and 90 degrees.".into()
        ),
    );
    let error = run(41.9, 32, "Scope/Missing").unwrap_err();
    assert!(error.to_string().contains("Scope/Missing"));
    let error = run(41.9, 32, "Scope/Zone").unwrap_err();
    assert!(
        error
            .to_string()
            .starts_with("Invalid or unsupported date/time (2000-01-32 13:00):")
    );
    assert!(backend.0.borrow().is_empty());

    let hours = run(41.9, 1, "Scope/Zone").unwrap();
    assert_eq!(
        (hours.date.as_str(), hours.timezone.as_str()),
        ("2000-01-01", "Scope/Zone")
    );
    assert_eq!(
        (
            hours.day_ruler.as_str(),
            hours.current_index,
            hours.current_ruler.as_str()
        ),
        ("Sun", 2, "Mars")
    );
    let midnight = 2_451_543.5 + 23.0 / 24.0;
    assert_eq!(
        backend.0.into_inner(),
        [
            HorizonRead::RiseSet(midnight, BodyId(0), 41.9, 12.5),
            HorizonRead::Transit(midnight, BodyId(0), 41.9, 12.5),
            HorizonRead::RiseSet(midnight + 1.0, BodyId(0), 41.9, 12.5),
            HorizonRead::Transit(midnight + 1.0, BodyId(0), 41.9, 12.5),
        ],
    );
    assert_eq!(hours.hours.len(), 4);
    for (index, (hour, (ruler, diurnal))) in hours
        .hours
        .iter()
        .zip([
            ("Sun", true),
            ("Mars", true),
            ("Venus", false),
            ("Moon", false),
        ])
        .enumerate()
    {
        assert_eq!(
            (hour.index, hour.ruler.as_str(), hour.is_diurnal),
            (index as i64 + 1, ruler, diurnal)
        );
    }
    for (model, expected) in [
        (hours.sunrise, "2000-01-01T06:00:00Z"),
        (hours.sunset, "2000-01-01T18:00:00Z"),
        (hours.next_sunrise, "2000-01-02T06:00:00Z"),
        (hours.hours[1].start, "2000-01-01T12:00:00Z"),
    ] {
        assert_eq!(
            model.to_utc().unwrap(),
            expected.parse::<DateTime<Utc>>().unwrap()
        );
    }
}
