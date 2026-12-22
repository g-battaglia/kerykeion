//! Downstream catalog and discovery contracts over application-owned fixtures.

use kerykeion_core::sky::fixed_stars::{
    self, DiscoveryChart, DiscoveryPosition, DiscoveryProvider, DiscoveryResult, FixedStarMetadata,
    catalog_projection,
};
use kerykeion_core::{KerykeionError, Result};
use std::cell::RefCell;
use std::collections::HashSet;

#[test]
fn catalog_constructors_and_lookups_preserve_original_values_and_order() {
    let row = FixedStarMetadata::new("Alpha-Star", Some(i32::MAX), Some("alLeo"), Some(-1.25));
    let custom = FixedStarMetadata::with_constellations(
        "Alpha-Star",
        None,
        Some("alLeo"),
        None,
        &[("Leo", "caller constellation")],
    );
    assert_eq!(row.name, "Alpha-Star");
    assert_eq!(row.slug, "Alpha_Star");
    assert_eq!(row.hip_number, Some(i64::from(i32::MAX)));
    assert_eq!(row.nomenclature.as_deref(), Some("alLeo"));
    assert_eq!(row.magnitude, Some(-1.25));
    assert_eq!(row.constellation.as_deref(), Some("Leo"));
    assert_eq!(
        custom.constellation.as_deref(),
        Some("caller constellation")
    );
    assert_eq!((custom.hip_number, custom.magnitude), (None, None));
    assert_eq!(fixed_stars::star_slug("  α-Star  "), "α_Star");
    assert_eq!(
        fixed_stars::constellation_from_nomenclature("th01OriA").as_deref(),
        Some("Orion")
    );
    assert_eq!(
        fixed_stars::constellation_from_nomenclature("unlisted"),
        None
    );

    let other = FixedStarMetadata::new("Other", None, None, None);
    let catalog = [row.clone(), custom.clone(), other.clone()];
    let native_sets = fixed_stars::catalog_lookup_sets_from_names(["Alpha-Star", "Other"]);
    assert_eq!(native_sets, fixed_stars::catalog_lookup_sets(&catalog));
    assert_eq!(
        native_sets,
        (
            HashSet::from(["alpha_star".into(), "other".into()]),
            HashSet::from(["alpha-star".into(), "other".into()]),
        )
    );
    assert_eq!(
        fixed_stars::known_star_slugs(&catalog),
        HashSet::from(["Alpha_Star".into(), "Other".into()])
    );
    assert_eq!(
        fixed_stars::find_star_index(&catalog, "alpha star"),
        Some(0)
    );
    assert!(std::ptr::eq(
        fixed_stars::find_star(&catalog, "Alpha_STAR").unwrap(),
        &catalog[0]
    ));
    assert!(fixed_stars::is_known_star_name_with_lookup(
        &native_sets,
        "Alpha-STAR"
    ));
    assert!(fixed_stars::is_known_star_name(&catalog, "other"));
    assert!(!fixed_stars::is_known_star_name(&catalog, "unknown"));
    let reordered = [
        other,
        FixedStarMetadata::new("ALPHA STAR", None, None, None),
    ];
    assert_eq!(
        fixed_stars::shared_catalog_names(&catalog, &reordered),
        ["Alpha-Star", "Other"]
    );
}

#[test]
fn catalog_policy_short_circuits_and_retains_caller_failures() {
    let trace = RefCell::new(Vec::new());
    let value = String::from(" A-B C ");
    let slug = catalog_projection::slug(
        &value,
        |value| Ok::<_, &str>(value.trim().into()),
        |value, from, to| {
            trace.borrow_mut().push(from.to_owned());
            Ok(value.replace(from, to))
        },
    );
    assert_eq!(slug, Ok("A_B_C".into()));
    assert_eq!(*trace.borrow(), [" ", "-"]);

    let result = catalog_projection::known_name(
        "raw",
        |_| Ok::<_, &str>(true),
        |_| panic!("name after slug hit"),
    );
    assert_eq!(result, Ok(true));
    assert_eq!(
        catalog_projection::known_name(
            "raw",
            |_| Ok::<_, &str>(false),
            |value| {
                assert_eq!(value, "raw");
                Err("second lookup")
            }
        ),
        Err("second lookup")
    );
    trace.borrow_mut().clear();
    let sets = catalog_projection::lookup_sets(&["first", "second"], |rows, field| {
        assert_eq!(rows, &["first", "second"]);
        trace.borrow_mut().push(field.to_owned());
        Ok::<_, &str>(field)
    });
    assert_eq!(sets, Ok(("slug", "name")));
    assert_eq!(*trace.borrow(), ["slug", "name"]);
    assert_eq!(
        catalog_projection::lookup_sets(&["first"], |_, field| {
            assert_eq!(field, "slug");
            Err::<&str, _>("slug unavailable")
        }),
        Err("slug unavailable")
    );

    let suffix = catalog_projection::constellation(
        &"alLeoA".to_owned(),
        |_| Ok::<_, &str>(true),
        |_| Ok(false),
        |value, start, stop| {
            assert_eq!(value, "alLeoA");
            Ok(match (start, stop) {
                (-3, None) => "eoA".into(),
                (-4, Some(-1)) => "Leo".into(),
                other => panic!("unexpected suffix request {other:?}"),
            })
        },
        |_| Ok(true),
        |candidate| Ok((candidate == "Leo").then_some("chosen constellation")),
        |record| Ok(record.is_some()),
    );
    assert_eq!(suffix, Ok(Some(Some("chosen constellation"))));
}

#[derive(Default)]
struct DiscoveryTrace {
    calls: RefCell<Vec<String>>,
    recover: bool,
}

impl DiscoveryTrace {
    fn record(&self, effect: String) {
        self.calls.borrow_mut().push(effect);
    }
}

impl DiscoveryProvider for DiscoveryTrace {
    fn ecliptic(&mut self, name: &str) -> Result<DiscoveryPosition> {
        self.record(format!("ecliptic {name}"));
        let longitude = match name {
            "Dim" => 100.25,
            "Bright" => 100.5,
            "Far" => 150.0,
            "Missing" => return Err(KerykeionError::ApplicationError("missing fixture".into())),
            other => panic!("unexpected star {other}"),
        };
        Ok(DiscoveryPosition {
            longitude,
            latitude: (name == "Dim").then_some(-1.0),
            speed: 0.125,
            source: (name != "Far").then(|| "SPK".into()),
        })
    }

    fn declination(&mut self, name: &str) -> Result<Option<f64>> {
        self.record(format!("declination {name}"));
        Ok(Some(42.0))
    }

    fn finish_star(&mut self, source: Option<String>) -> Result<Option<String>> {
        self.record(format!("finish {source:?}"));
        Ok(source.map(|_| "LEB".into()))
    }

    fn recoverable(&self, error: &KerykeionError) -> bool {
        assert_eq!(error.to_string(), "missing fixture");
        self.record("recoverable".into());
        self.recover
    }
}

#[test]
fn discovery_preserves_chart_fields_and_provider_order_for_hits_misses_and_failure() {
    let backend = super::SyntheticBackend::default();
    let mut input = super::input();
    input.active_points = Some(vec![
        kerykeion_core::foundation::points::AstrologicalPoint::Sun,
    ]);
    let subject = super::subject::create_subject(&backend, &input).unwrap();
    let chart = DiscoveryChart::from_subject(&subject);
    assert_eq!(chart.points, [("Sun".into(), 100.0)]);
    assert_eq!(chart.cusps, Some(subject.cusp_longitudes()));
    let catalog = [
        FixedStarMetadata::new("Dim", None, None, Some(3.0)),
        FixedStarMetadata::new("Far", None, None, None),
        FixedStarMetadata::new("Missing", None, None, None),
        FixedStarMetadata::new("Bright", None, None, Some(-1.0)),
        FixedStarMetadata::new("Dim", None, None, Some(-10.0)),
    ];
    let mut provider = DiscoveryTrace {
        recover: true,
        ..DiscoveryTrace::default()
    };
    let result: DiscoveryResult =
        fixed_stars::discover(&subject, &catalog, &mut provider, 1.0).unwrap();
    assert_eq!((result.scanned, result.unresolved), (4, 1));
    assert_eq!(result.skipped, ["Skipping star Missing: missing fixture"]);
    let [bright, dim] = result.points.as_slice() else {
        panic!("expected two discovered points");
    };
    assert_eq!(bright.name, "Bright");
    assert_eq!(
        (bright.longitude, bright.latitude, bright.speed),
        (Some(100.5), None, Some(0.125))
    );
    assert_eq!(bright.source.as_deref(), Some("LEB"));
    assert_eq!(bright.declination, Some(42.0));
    assert!(bright.house.is_some());
    assert_eq!(dim.name, "Dim");
    assert_eq!(dim.latitude, Some(-1.0));
    assert_eq!(dim.magnitude, Some(3.0));
    assert_eq!(
        *provider.calls.borrow(),
        [
            "ecliptic Dim",
            "declination Dim",
            "finish Some(\"SPK\")",
            "ecliptic Far",
            "finish None",
            "ecliptic Missing",
            "finish None",
            "recoverable",
            "ecliptic Bright",
            "declination Bright",
            "finish Some(\"SPK\")",
        ]
    );

    let mut provider = DiscoveryTrace::default();
    let error = fixed_stars::discover_chart(&chart, &catalog, &mut provider, 1.0).unwrap_err();
    assert_eq!(
        error,
        KerykeionError::ApplicationError("missing fixture".into())
    );
    assert_eq!(
        provider.calls.into_inner(),
        [
            "ecliptic Dim",
            "declination Dim",
            "finish Some(\"SPK\")",
            "ecliptic Far",
            "finish None",
            "ecliptic Missing",
            "finish None",
            "recoverable",
        ]
    );
}

#[test]
fn discovery_validation_and_complete_swiss_warning_preserve_exact_inputs() {
    let day = 2_451_545.25_f64;
    assert_eq!(
        fixed_stars::discovery_day(Some(day), 0.0)
            .unwrap()
            .to_bits(),
        day.to_bits()
    );
    assert!(matches!(
        fixed_stars::discovery_day(None, f64::NAN),
        Err(KerykeionError::InvalidConfiguration(_))
    ));
    assert!(matches!(
        fixed_stars::discovery_day(None, 1.0),
        Err(KerykeionError::ApplicationError(_))
    ));
    let Err(KerykeionError::ApplicationWithCause { message, cause }) =
        fixed_stars::discovery_day(Some(f64::INFINITY), 1.0)
    else {
        panic!("expected finite date error and cause");
    };
    assert_eq!(
        message,
        "Subject Julian Day must be a finite number, got inf."
    );
    assert_eq!(
        *cause,
        KerykeionError::InvalidConfiguration("julian_day must be a finite number".into())
    );

    let catalog = DiscoveryResult {
        scanned: 2,
        unresolved: 2,
        ..DiscoveryResult::default()
    };
    let explicit = fixed_stars::swiss_discovery_warning(&catalog, Some("/selected/stars")).unwrap();
    assert!(explicit.contains("2 of 2 catalog stars (100%)"));
    assert!(explicit.contains("KERYKEION_EPHE_PATH (/selected/stars)"));
    let blank = fixed_stars::swiss_discovery_warning(&catalog, Some("")).unwrap();
    assert!(blank.contains("KERYKEION_EPHE_PATH (<unset>)"));
    assert!(fixed_stars::swiss_discovery_warning(&DiscoveryResult::default(), None).is_none());
}
