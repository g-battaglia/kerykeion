//! Public drawer presentation, renderer options and template selection.

use chrono::Duration;
use kerykeion_core::foundation::angles::point_from_degree;
use kerykeion_core::foundation::error::KerykeionError;
use kerykeion_core::foundation::models::PolarHouseFallback;
use kerykeion_core::foundation::points::{AstrologicalPoint, MotionState, PointType};
use kerykeion_core::rendering::charts::geometry_state::{column_count_by, typed_initial_width};
use kerykeion_core::rendering::charts::wheel::aspect_lookup::first_named;
use kerykeion_core::rendering::charts::wheel::template::{Part, parts, substitute_by};
use kerykeion_core::rendering::charts::{
    ChartDrawerOptions, ChartStyle, DrawerPresentation, GlyphSize, ModernPointSetting,
    RenderPointSource, SvgRenderOptions, draw_modern_single_parts, initial_renderer_width,
    modern_aspect_symbol_degrees, offset_components_to_decimal_hours,
    time_components_to_decimal_hours, timedelta_to_decimal_hours,
};
use kerykeion_core::subjects::chart_data::{ChartData, ChartType};
use kerykeion_core::{ChartDataFactory, ChartDrawer};
use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::{Rc, Weak};

#[test]
fn public_template_tokens_keep_code_point_spans_and_original_syntax() {
    let input: Vec<_> = "🌙$$:${a}:$b_2:$? $z".chars().map(u32::from).collect();
    let tokens: Vec<Part> = parts(&input);
    assert_eq!(
        tokens,
        [
            Part::Literal(0..1),
            Part::Dollar,
            Part::Literal(3..4),
            Part::Value {
                name: 6..7,
                token: 4..8
            },
            Part::Literal(8..9),
            Part::Value {
                name: 10..13,
                token: 9..13
            },
            Part::Literal(13..14),
            Part::Invalid(14..15),
            Part::Literal(15..17),
            Part::Value {
                name: 18..19,
                token: 17..19
            },
        ]
    );
    let raw = [0xD800, 36, 123, 57, 125, 36, 123, 97];
    assert_eq!(
        parts(&raw),
        [
            Part::Literal(0..1),
            Part::Invalid(1..5),
            Part::Invalid(5..8)
        ]
    );
}

#[derive(Debug, PartialEq, Eq)]
enum Visit {
    Literal(Range<usize>),
    Dollar,
    Value(Range<usize>),
    Invalid(usize),
}

#[test]
fn template_substitution_preserves_raw_values_and_short_circuits_callbacks() {
    let input: Vec<_> = "🌙$$:${a}:$b_2:$? $z".chars().map(u32::from).collect();
    let trace = RefCell::new(Vec::new());
    let record = |event: Visit| trace.borrow_mut().push(event);
    let render = |source: &[u32], failure: Option<&str>| {
        substitute_by(
            source,
            |span| {
                record(Visit::Literal(span.clone()));
                Ok(source[span]
                    .iter()
                    .map(|value| char::from_u32(*value).unwrap())
                    .collect())
            },
            || {
                record(Visit::Dollar);
                Ok("$".to_owned())
            },
            |span| {
                record(Visit::Value(span.clone()));
                match &source[span] {
                    [97] if failure == Some("mapping") => Err("mapping"),
                    [97] => Ok("$unexpanded".to_owned()),
                    [98, 95, 50] => Ok("two".to_owned()),
                    _ => panic!("unexpected name"),
                }
            },
            |index| {
                record(Visit::Invalid(index));
                Err("invalid")
            },
        )
    };
    assert_eq!(
        render(&input[..14], None).unwrap(),
        ["🌙", "$", ":", "$unexpanded", ":", "two", ":"]
    );
    assert_eq!(
        trace.take(),
        [
            Visit::Literal(0..1),
            Visit::Dollar,
            Visit::Literal(3..4),
            Visit::Value(6..7),
            Visit::Literal(8..9),
            Visit::Value(10..13),
            Visit::Literal(13..14),
        ]
    );
    assert_eq!(render(&input, None), Err("invalid"));
    assert_eq!(
        trace.take(),
        [
            Visit::Literal(0..1),
            Visit::Dollar,
            Visit::Literal(3..4),
            Visit::Value(6..7),
            Visit::Literal(8..9),
            Visit::Value(10..13),
            Visit::Literal(13..14),
            Visit::Invalid(14),
        ]
    );
    assert_eq!(render(&input, Some("mapping")), Err("mapping"));
    assert_eq!(
        trace.into_inner(),
        [
            Visit::Literal(0..1),
            Visit::Dollar,
            Visit::Literal(3..4),
            Visit::Value(6..7)
        ]
    );
}

#[derive(Debug)]
struct Ink {
    name: &'static str,
    color: Option<&'static str>,
}

#[test]
fn aspect_name_lookup_keeps_the_first_matching_row_and_original_failures() {
    let trace = RefCell::new(Vec::new());
    let old = RefCell::<Weak<Ink>>::new(Weak::new());
    let matched = RefCell::<Weak<Ink>>::new(Weak::new());
    let next = Cell::new(0);
    let result = first_named(
        || match next.replace(next.get() + 1) {
            0 => {
                trace.borrow_mut().push("next nonmatch");
                let row = Rc::new(Ink {
                    name: "square",
                    color: Some("unused"),
                });
                old.replace(Rc::downgrade(&row));
                Ok::<_, &'static str>(Some(row))
            }
            1 => {
                trace.borrow_mut().push("next match");
                assert_eq!(old.borrow().strong_count(), 1);
                let row = Rc::new(Ink {
                    name: "trine",
                    color: None,
                });
                matched.replace(Rc::downgrade(&row));
                Ok(Some(row))
            }
            _ => panic!("a later matching row must not be read"),
        },
        |row| {
            trace.borrow_mut().push(row.name);
            Ok(row.name == "trine")
        },
        |row| {
            trace.borrow_mut().push("read selected ink");
            assert_eq!(old.borrow().strong_count(), 0);
            Ok(Rc::new(Ink {
                name: "ink",
                color: row.color,
            }))
        },
    )
    .unwrap()
    .unwrap();
    assert!(Rc::ptr_eq(&result.0, &matched.borrow().upgrade().unwrap()));
    assert_eq!(result.1.color, None);
    assert_eq!(
        trace.into_inner(),
        [
            "next nonmatch",
            "square",
            "next match",
            "trine",
            "read selected ink"
        ]
    );
    drop(result);
    assert_eq!(matched.borrow().strong_count(), 0);

    for failed_step in 0..3 {
        let calls = Cell::new(0);
        let step = || {
            let index = calls.replace(calls.get() + 1);
            if index == failed_step {
                Err(index)
            } else {
                Ok(())
            }
        };
        let error = first_named(
            || step().map(|()| Some("row")),
            |_| step().map(|()| true),
            |_| step().map(|()| "value"),
        );
        assert_eq!(error, Err(failed_step));
        assert_eq!(calls.get(), failed_step + 1);
    }
}

#[test]
fn renderer_width_and_column_helpers_select_exact_values_in_callback_order() {
    for (limit, expected, visits) in [
        (Some(0), 1, &[0][..]),
        (Some(1), 2, &[0, 1][..]),
        (Some(2), 3, &[0, 1, 2][..]),
        (None, 4, &[0, 1, 2][..]),
    ] {
        let mut trace = Vec::new();
        let columns = column_count_by(|index| {
            trace.push(index);
            Ok::<_, &str>(limit == Some(index))
        });
        assert_eq!(columns, Ok(expected));
        assert_eq!(trace.as_slice(), visits);
    }
    let mut trace = Vec::new();
    let columns = column_count_by(|index| {
        trace.push(index);
        if index == 1 {
            Err("comparison failure")
        } else {
            Ok(false)
        }
    });
    assert_eq!(columns, Err("comparison failure"));
    assert_eq!(trace, [0, 1]);

    for (chart, table, comparisons, width) in [
        (ChartType::Natal, false, true, 870),
        (ChartType::Composite, true, true, 870),
        (ChartType::SingleReturnChart, true, false, 870),
        (ChartType::Transit, false, true, 1250),
        (ChartType::Progression, true, false, 1250),
        (ChartType::Synastry, false, true, 1570),
        (ChartType::Synastry, true, false, 1250),
        (ChartType::DualReturnChart, false, true, 1320),
        (ChartType::DualReturnChart, true, false, 1250),
    ] {
        assert_eq!(typed_initial_width(chart, table, comparisons), width);
        assert_eq!(initial_renderer_width(chart, table, comparisons), width);
    }
}

#[test]
fn presentation_aligns_subject_names_settings_and_original_dynamic_indices() {
    let (first, second) = super::subjects();
    let mut chart = ChartDataFactory::new().transit(&first, &second).unwrap();
    let ChartData::Dual(dual) = &mut chart else {
        panic!("expected typed transit chart");
    };
    dual.active_points = vec!["Moon".into(), "Sun".into()];
    let star =
        |longitude, name| point_from_degree(longitude, name, PointType::AstrologicalPoint).unwrap();
    let midpoint =
        |longitude| point_from_degree(longitude, "Sun_Moon_Midpoint", PointType::Midpoint).unwrap();
    dual.first_subject.fixed_stars = vec![star(5.0, "First Catalog"), star(15.0, "First Catalog")];
    dual.first_subject.active_midpoints = vec![midpoint(7.0), midpoint(20.0)];
    dual.second_subject.fixed_stars = vec![star(25.0, "Second Catalog")];
    dual.second_subject.city = "Second city".into();

    let presentation: DrawerPresentation =
        ChartDrawer::new(&chart).unwrap().presentation().unwrap();
    assert_eq!(presentation.location, "Second city");
    assert_eq!(
        presentation.first_point_names,
        ["Sun", "Moon", "First Catalog", "Sun_Moon_Midpoint"]
    );
    assert_eq!(
        presentation.second_point_names,
        ["Sun", "Moon", "Second Catalog"]
    );
    assert_eq!(
        presentation
            .second_settings
            .iter()
            .map(|row| row.name.as_str())
            .collect::<Vec<_>>(),
        ["Sun", "Moon", "Second Catalog"]
    );
    assert_eq!(
        presentation.first_point_sources,
        [
            RenderPointSource::Field(AstrologicalPoint::Sun),
            RenderPointSource::Field(AstrologicalPoint::Moon),
            RenderPointSource::FixedStar(1),
            RenderPointSource::ActiveMidpoint(1),
        ]
    );
    assert_eq!(
        presentation.second_point_sources,
        [
            RenderPointSource::Field(AstrologicalPoint::Sun),
            RenderPointSource::Field(AstrologicalPoint::Moon),
            RenderPointSource::FixedStar(0),
        ]
    );
    let RenderPointSource::FixedStar(index) = presentation.first_point_sources[2] else {
        panic!("expected fixed-star index");
    };
    assert_eq!(index, 1);
    let RenderPointSource::ActiveMidpoint(index) = presentation.first_point_sources[3] else {
        panic!("expected midpoint index");
    };
    assert_eq!(index, 1);
    assert!(presentation.crowding_notice.is_none());
}

#[test]
fn presentation_crowding_counts_active_setting_rows_but_excludes_fixed_stars() {
    let (first, _) = super::subjects();
    let mut chart = ChartDataFactory::new().natal(&first).unwrap();
    let ChartData::Single(single) = &mut chart else {
        panic!("expected typed natal chart");
    };
    single.active_points = vec!["Sun".into()];
    single.subject.fixed_stars =
        vec![point_from_degree(6.0, "Pinned Catalog", PointType::AstrologicalPoint).unwrap()];
    let sun_row = ChartDrawerOptions::default()
        .celestial_points_settings
        .into_iter()
        .find(|row| row.name == "Sun")
        .unwrap();
    for (count, expected) in [
        (24, None),
        (
            25,
            Some(
                "ChartDrawer detected 25 active celestial points; rendering may look crowded beyond 24.",
            ),
        ),
    ] {
        let settings = (0..count)
            .map(|index| {
                let mut row = sun_row.clone();
                row.id = index;
                row
            })
            .collect();
        let presentation = ChartDrawer::with_options(
            &chart,
            ChartDrawerOptions {
                auto_size: false,
                celestial_points_settings: settings,
                ..ChartDrawerOptions::default()
            },
        )
        .unwrap()
        .presentation()
        .unwrap();
        assert_eq!(
            presentation.first_settings.len(),
            usize::try_from(count + 1).unwrap()
        );
        assert_eq!(presentation.crowding_notice.as_deref(), expected);
        assert!(
            presentation.second_point_names.is_empty() && presentation.second_settings.is_empty()
        );
    }
}

#[test]
fn drawer_ring_cluster_and_single_call_overrides_stay_independent() {
    let (first, _) = super::subjects();
    let chart = ChartDataFactory::new().natal(&first).unwrap();
    let drawer = ChartDrawer::with_options(
        &chart,
        ChartDrawerOptions {
            show_zodiac_background_ring: false,
            glyph_size: GlyphSize::Small,
            ..ChartDrawerOptions::default()
        },
    )
    .unwrap();
    let default = ChartDrawer::new(&chart)
        .unwrap()
        .render_modern_wheel()
        .unwrap();
    assert!(default.svg.contains("kr:node='ZodiacBackgrounds'"));
    assert!(!default.svg.contains("kr:glyphsize="));
    let baseline = drawer.render_modern_wheel().unwrap();
    assert!(!baseline.svg.contains("kr:node='ZodiacBackgrounds'"));
    assert!(baseline.svg.contains("kr:glyphsize='small'"));

    let with_ring = drawer
        .render_modern_wheel_with_options(&SvgRenderOptions {
            show_zodiac_background_ring: Some(true),
            ..SvgRenderOptions::default()
        })
        .unwrap();
    assert!(with_ring.svg.contains("kr:node='ZodiacBackgrounds'"));
    assert!(with_ring.svg.contains("kr:glyphsize='small'"));
    assert_eq!(drawer.render_modern_wheel().unwrap(), baseline);
}

#[test]
fn drawer_motion_and_polar_fallback_options_select_their_display_layers() {
    let (first, _) = super::subjects();
    let mut chart = ChartDataFactory::new().natal(&first).unwrap();
    let ChartData::Single(single) = &mut chart else {
        panic!("expected typed natal chart");
    };
    let sun = single.subject.sun.as_mut().unwrap();
    sun.motion_state = Some(MotionState::StationaryRetrograde);
    sun.retrograde = Some(true);
    single
        .subject
        .polar_house_fallbacks
        .push(PolarHouseFallback {
            strategy: "substitute_system".into(),
            requested_house_system_identifier: single
                .subject
                .houses_system_identifier
                .code()
                .to_string(),
            requested_house_system_name: Some(single.subject.houses_system_name.clone()),
            used_house_system_identifier: "O".into(),
            used_house_system_name: Some("Porphyry".into()),
            latitude: 72.0,
            used_latitude: 72.0,
            threshold: None,
            obliquity: None,
            affects: vec!["house_cusps".into()],
            message: "supplied polar fallback".into(),
        });

    let draw = |motion, note| {
        ChartDrawer::with_options(
            &chart,
            ChartDrawerOptions {
                style: ChartStyle::Classic,
                show_motion_state: motion,
                show_polar_fallback_note: note,
                ..ChartDrawerOptions::default()
            },
        )
        .unwrap()
    };
    let hidden = draw(false, false);
    let motion = draw(true, false);
    for (drawer, expected) in [(hidden, false), (motion, true)] {
        let svg = drawer.render_wheel().unwrap().svg;
        assert_eq!(svg.contains(">SR</text>"), expected);
    }
    for note in [false, true] {
        let mut rows = std::collections::HashMap::new();
        draw(false, note).set_renderer_info_rows(&mut rows).unwrap();
        assert!(rows.values().any(|row| row.contains("Porphyry")));
        assert_eq!(rows.values().any(|row| row.contains("Porphyry*")), note);
    }
}

#[test]
fn supplied_modern_point_ink_distinguishes_omitted_null_and_last_matching_name() {
    let missing: ModernPointSetting =
        serde_json::from_value(serde_json::json!({"name": "sUn"})).unwrap();
    let null: ModernPointSetting =
        serde_json::from_value(serde_json::json!({"name": "SuN", "color": null})).unwrap();
    assert_eq!(missing.name, "sUn");
    assert_eq!(
        missing.color.as_deref(),
        Some("var(--kerykeion-chart-color-paper-0, #333333)")
    );
    assert_eq!(null.color, None);
    let supplied = ModernPointSetting {
        name: "SUN".into(),
        color: Some("#cc2200".into()),
    };
    let point = point_from_degree(12.0, "Sun", PointType::AstrologicalPoint).unwrap();
    let houses: Vec<_> = (0..12)
        .map(|i| point_from_degree(f64::from(i) * 30.0, "House", PointType::House).unwrap())
        .collect();
    let houses: Vec<_> = houses.iter().collect();
    let render = |settings: &[ModernPointSetting]| {
        draw_modern_single_parts(
            &[&point],
            &houses,
            &[],
            kerykeion_core::rendering::charts::ModernWheelLayout {
                seventh: 180.0,
                ring: false,
                motion: false,
                movement: false,
                glyph_size: "medium",
            },
            kerykeion_core::rendering::charts::ModernWheelSettings {
                points: settings,
                aspects: &[],
            },
            false,
            None,
        )
        .unwrap()
    };
    assert!(render(std::slice::from_ref(&missing)).contains(
        r##"xlink:href="#Sun" kr:slug="Sun" kr:node="Glyph" fill="var(--kerykeion-chart-color-paper-0, #333333)""##
    ));
    assert!(
        render(&[missing.clone(), null.clone()])
            .contains(r##"xlink:href="#Sun" kr:slug="Sun" kr:node="Glyph" fill="None""##)
    );
    assert!(
        render(&[missing, null, supplied])
            .contains(r##"xlink:href="#Sun" kr:slug="Sun" kr:node="Glyph" fill="#cc2200""##)
    );
}

#[test]
fn renderer_aspect_symbols_and_decimal_hours_keep_exact_scalar_boundaries() {
    for (name, degrees) in [
        ("square", Some(90)),
        ("inconjunct", Some(150)),
        ("quincunx", Some(150)),
        ("parallel", None),
        ("Square", None),
        ("", None),
    ] {
        assert_eq!(modern_aspect_symbol_degrees(name), degrees);
    }
    assert_eq!(
        time_components_to_decimal_hours(3_000_000_000, 30, 900).to_bits(),
        3_000_000_000.75_f64.to_bits()
    );
    assert_eq!(
        offset_components_to_decimal_hours(Some((-1, 81_000)))
            .unwrap()
            .to_bits(),
        (-1.5_f64).to_bits()
    );
    let negative_fraction = -0.0002777777777787094_f64;
    assert_eq!(
        timedelta_to_decimal_hours(Some(Duration::microseconds(-1)))
            .unwrap()
            .to_bits(),
        negative_fraction.to_bits()
    );
    assert_eq!(
        offset_components_to_decimal_hours(Some((-1, 86_399)))
            .unwrap()
            .to_bits(),
        negative_fraction.to_bits()
    );
    assert_eq!(
        timedelta_to_decimal_hours(Some(Duration::microseconds(1_999_999)))
            .unwrap()
            .to_bits(),
        0.0002777777777777778_f64.to_bits()
    );
    let missing = KerykeionError::InvalidDateTime("datetime_offset is None".into());
    assert_eq!(
        offset_components_to_decimal_hours(None),
        Err(missing.clone())
    );
    assert_eq!(timedelta_to_decimal_hours(None), Err(missing));
}

#[test]
fn default_output_directory_keeps_raw_home_precedence_and_missing_error() {
    use kerykeion_core::rendering::charts::default_output_dir;
    use std::{path::PathBuf, process::Command};

    const MODE: &str = "KERYKEION_RUST_OUTPUT_DIRECTORY_CASE";
    match std::env::var(MODE).as_deref() {
        Ok("home") => {
            assert_eq!(default_output_dir().unwrap(), PathBuf::from("raw-home"));
            return;
        }
        Ok("profile") => {
            assert_eq!(
                default_output_dir().unwrap(),
                PathBuf::from("~/raw-profile")
            );
            return;
        }
        Ok("missing") => {
            assert_eq!(
                default_output_dir(),
                Err(KerykeionError::io_diagnostic(
                    String::new(),
                    "Could not determine the home directory: set HOME (or USERPROFILE on Windows) or pass an explicit output path.",
                    std::io::ErrorKind::NotFound,
                ))
            );
            return;
        }
        Ok(value) => panic!("unknown child mode {value}"),
        Err(_) => {}
    }

    for (case, home, profile) in [
        ("home", Some("raw-home"), Some("ignored-profile")),
        ("profile", Some(""), Some("~/raw-profile")),
        ("missing", None, None),
    ] {
        let mut child = Command::new(std::env::current_exe().unwrap());
        child.args([
            "--exact",
            "final_chart_contracts::default_output_directory_keeps_raw_home_precedence_and_missing_error",
        ]).env(MODE, case).env_remove("HOME").env_remove("USERPROFILE");
        if let Some(home) = home {
            child.env("HOME", home);
        }
        if let Some(profile) = profile {
            child.env("USERPROFILE", profile);
        }
        let output = child.output().unwrap();
        assert!(
            output.status.success(),
            "{case}: {}",
            String::from_utf8_lossy(&output.stdout)
        );
        assert!(
            String::from_utf8_lossy(&output.stdout).contains("1 passed"),
            "child exact selector must execute"
        );
    }
}
