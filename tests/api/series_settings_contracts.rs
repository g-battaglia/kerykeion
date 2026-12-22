//! Consumer contracts for sampled birth inputs, grid limits and settings tables.

use chrono::{TimeZone, Utc};
use kerykeion_core::KerykeionError;
use kerykeion_core::configuration::settings::{
    ArabicPartFormula, arabic_part_day_formula, arabic_part_night_formula, arabic_parts,
    default_natal_point_orb_adjustments, mean_daily_motions, tno_planet_numbers,
};
use kerykeion_core::foundation::enums::ZodiacType;
use kerykeion_core::foundation::host_timezone::HostTimezonePaths;
use kerykeion_core::foundation::points::AstrologicalPoint;
use kerykeion_core::foundation::systems::{HouseSystem, Perspective, SiderealMode};
use kerykeion_core::subjects::subject::{BirthData, create_subject};
use kerykeion_core::techniques::ephemeris::{
    EphemerisRequest, SampleInstant, SeriesBound, SeriesGridRequest, StepType, build_grid_using,
    create_series_subjects, create_subjects_using, get_ephemeris_data, resolve_sample_inputs,
};
use std::collections::HashMap;
use std::sync::Arc;

#[test]
fn ephemeris_request_sample_options_preserve_defaults_and_cast_overrides() {
    use AstrologicalPoint::{Moon, Sun};
    let defaults = EphemerisRequest::default();
    assert_eq!(defaults.lat.to_bits(), 51.4769_f64.to_bits());
    assert_eq!(defaults.zodiac_type, ZodiacType::Tropical);
    assert_eq!(defaults.sidereal_mode, None);
    assert_eq!(defaults.houses_system, HouseSystem::Placidus);
    assert_eq!(defaults.perspective_type, Perspective::ApparentGeocentric);
    assert_eq!(defaults.custom_ayanamsa_t0, None);
    assert_eq!(defaults.custom_ayanamsa_ayan_t0, None);
    assert_eq!(defaults.active_points, None);
    assert_eq!(defaults.active_fixed_stars, None);
    assert_eq!(defaults.altitude, None);
    assert!(!defaults.calculate_dignities);

    let noon = Utc.with_ymd_and_hms(2024, 1, 1, 12, 0, 0).unwrap();
    let mut request = EphemerisRequest {
        start: SeriesBound::Instant(noon),
        end: SeriesBound::Instant(noon),
        lat: 48.875,
        zodiac_type: ZodiacType::Sidereal,
        sidereal_mode: Some(SiderealMode::User),
        houses_system: HouseSystem::WholeSign,
        perspective_type: Perspective::Topocentric,
        custom_ayanamsa_t0: Some(2451545.0),
        custom_ayanamsa_ayan_t0: Some(-0.0),
        active_points: Some(vec![Sun, Moon]),
        active_fixed_stars: Some(vec!["Regulus".into()]),
        altitude: Some(125.5),
        calculate_dignities: true,
        ..defaults
    };
    let backend = super::support::SyntheticBackend::default();
    let subjects = create_series_subjects(&backend, &request).unwrap();
    assert_eq!(subjects.len(), 1);
    let subject = &subjects[0];
    assert_eq!(subject.metadata.lat.to_bits(), 48.875_f64.to_bits());
    assert_eq!(subject.zodiac_type, ZodiacType::Sidereal);
    assert_eq!(subject.sidereal_mode, Some(SiderealMode::User));
    assert_eq!(subject.houses_system_identifier, HouseSystem::WholeSign);
    assert_eq!(subject.perspective_type, Perspective::Topocentric);
    assert_eq!(subject.custom_ayanamsa_t0, Some(2451545.0));
    assert_eq!(
        subject.custom_ayanamsa_ayan_t0.unwrap().to_bits(),
        (-0.0_f64).to_bits()
    );
    assert_eq!(subject.active_points, [Sun, Moon]);
    assert_eq!(subject.altitude, Some(125.5));
    assert!(subject.sun.as_ref().unwrap().essential_dignity.is_some());

    let projected = get_ephemeris_data(&backend, &request).unwrap();
    // The synthetic catalog refuses the selected star. Its requested ring
    // remains present and empty in the lightweight sample projection.
    assert_eq!(projected[0].fixed_stars, Some(vec![]));
    request.active_fixed_stars = None;
    request.calculate_dignities = false;
    assert_eq!(
        get_ephemeris_data(&backend, &request).unwrap()[0].fixed_stars,
        None
    );
    let subjects = create_series_subjects(&backend, &request).unwrap();
    assert_eq!(subjects[0].sun.as_ref().unwrap().essential_dignity, None);
}

#[test]
fn grid_enforces_only_the_selected_hourly_or_minute_cap() {
    let defaults = EphemerisRequest::default();
    assert_eq!(defaults.max_hours, Some(8760));
    assert_eq!(defaults.max_minutes, Some(525_600));
    let paths = HostTimezonePaths::from_python_tzpath(None);
    let zone = Arc::new(paths.resolve("Etc/UTC").unwrap());
    let start = Utc.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap();

    for (step, suffix, unit) in [
        (StepType::Hours, "hours", chrono::Duration::hours(1)),
        (StepType::Minutes, "minutes", chrono::Duration::minutes(1)),
    ] {
        let mut request = EphemerisRequest {
            start: SeriesBound::Instant(start),
            end: SeriesBound::Instant(start + unit * 2),
            step_type: step,
            max_hours: Some(2),
            max_minutes: Some(2),
            ..defaults.clone()
        };
        let build = |grid: &SeriesGridRequest| {
            build_grid_using(
                grid,
                |key| {
                    assert_eq!(key, "Etc/UTC");
                    Ok(zone.clone())
                },
                &mut |_| panic!("a small grid does not emit a size warning"),
            )
        };
        let mut grid = SeriesGridRequest::from(&request);
        assert_eq!((grid.max_hours, grid.max_minutes), (Some(2), Some(2)));
        let error = build(&grid).unwrap_err();
        let KerykeionError::InvalidDateTime(message) = error else {
            panic!("unexpected cap error: {error}");
        };
        assert_eq!(
            message,
            format!(
                "Too many {suffix}: 3 > 2. To prevent this error, set max_{suffix} to a higher value or reduce the date range."
            )
        );

        let (selected, unrelated) = match step {
            StepType::Hours => (&mut grid.max_hours, &mut request.max_hours),
            StepType::Minutes => (&mut grid.max_minutes, &mut request.max_minutes),
            StepType::Days => unreachable!(),
        };
        *selected = Some(0);
        let samples = build(&grid).unwrap();
        assert_eq!(
            samples.iter().map(|sample| sample.utc).collect::<Vec<_>>(),
            [start, start + unit, start + unit * 2]
        );
        *unrelated = None;
        assert_eq!(build(&SeriesGridRequest::from(&request)).unwrap(), samples);
    }
}

#[test]
fn manual_samples_keep_labels_order_and_the_supplied_fold_choice() {
    let paths = HostTimezonePaths::from_python_tzpath(None);
    let zone = Arc::new(paths.resolve("Europe/Rome").unwrap());
    let early = Utc.with_ymd_and_hms(2024, 10, 27, 0, 30, 0).unwrap();
    let late = Utc.with_ymd_and_hms(2024, 10, 27, 1, 30, 0).unwrap();
    let local = Utc
        .with_ymd_and_hms(2024, 10, 27, 2, 30, 0)
        .unwrap()
        .naive_utc();
    let inputs = [(local, None), (local, Some(early)), (local, None)];
    for (is_dst, chosen) in [(true, early), (false, late)] {
        let samples = resolve_sample_inputs(&inputs, zone.clone(), 12.5, is_dst).unwrap();
        assert_eq!(
            samples.iter().map(|sample| sample.utc).collect::<Vec<_>>(),
            [chosen, early, chosen]
        );
        assert_eq!(
            samples
                .iter()
                .map(|sample| sample.date.as_str())
                .collect::<Vec<_>>(),
            [
                "2024-10-27T02:30:00",
                "2024-10-27T02:30:00+02:00",
                "2024-10-27T02:30:00",
            ]
        );
    }
}

#[test]
fn sampled_subject_callback_keeps_typed_inputs_order_and_first_failure() {
    let paths = HostTimezonePaths::from_python_tzpath(None);
    let template = BirthData {
        city: Some("Sample city".into()),
        nation: Some("GB".into()),
        tz_str: Some("Etc/UTC".into()),
        ..super::input()
    };
    let series = [1, 2, 3].map(|day| SampleInstant {
        utc: Utc.with_ymd_and_hms(2024, 1, day, 12, 30, 45).unwrap(),
        date: format!("caller label {day}"),
    });
    let backend = super::support::SyntheticBackend::default();
    let mut visited = Vec::new();
    let subjects = create_subjects_using(&template, &series, &paths, &mut |data| {
        assert_eq!(data.name, template.name);
        assert_eq!(data.city, template.city);
        assert_eq!(data.nation, template.nation);
        assert_eq!(data.active_points, template.active_points);
        assert_eq!(
            (data.year, data.month, data.hour, data.minute, data.seconds),
            (Some(2024), Some(1), Some(12), Some(30), 45)
        );
        visited.push(data.day.unwrap());
        create_subject(&backend, &data)
    })
    .unwrap();
    assert_eq!(visited, [1, 2, 3]);
    assert_eq!(
        subjects
            .iter()
            .map(|subject| subject.metadata.iso_formatted_utc_datetime.as_str())
            .collect::<Vec<_>>(),
        [
            "2024-01-01T12:30:45+00:00",
            "2024-01-02T12:30:45+00:00",
            "2024-01-03T12:30:45+00:00"
        ]
    );

    visited.clear();
    let error = create_subjects_using(&template, &series, &paths, &mut |data| {
        let day = data.day.unwrap();
        visited.push(day);
        if day == 2 {
            return Err(KerykeionError::BackendFailure("sample refused".into()));
        }
        create_subject(&backend, &data)
    })
    .unwrap_err();
    assert!(
        matches!(error, KerykeionError::BackendFailure(message) if message == "sample refused")
    );
    assert_eq!(visited, [1, 2]);

    visited.clear();
    let error = create_subjects_using(&template, &series, &paths, &mut |data| {
        visited.push(data.day.unwrap());
        let mut subject = create_subject(&backend, &data)?;
        subject.metadata.julian_day += 1.0 / 24.0;
        Ok(subject)
    })
    .unwrap_err();
    assert!(
        matches!(error, KerykeionError::InvalidConfiguration(message)
        if message.starts_with("Cannot represent 2024-01-01T12:30:45+00:00 in Etc/UTC:"))
    );
    assert_eq!(visited, [1]);
}

#[test]
fn settings_lot_maps_and_formulas_preserve_operand_order() {
    use ArabicPartFormula::{DayNight, Single};
    use AstrologicalPoint::{
        Ascendant, Jupiter, Moon, ParsAmoris, ParsFidei, ParsFortunae, ParsSpiritus, Saturn, Sun,
        Venus,
    };
    assert_eq!(
        arabic_parts(),
        HashMap::from([
            (ParsFortunae, (Ascendant, Moon, Sun, DayNight)),
            (ParsSpiritus, (Ascendant, Sun, Moon, DayNight)),
            (ParsAmoris, (Ascendant, Venus, Sun, Single)),
            (ParsFidei, (Ascendant, Jupiter, Saturn, Single)),
        ])
    );
    assert_eq!(arabic_part_day_formula(350.0, 40.0, 10.0), 380.0);
    assert_eq!(arabic_part_night_formula(10.0, 40.0, 10.0), -20.0);
    // These exact binary64 outcomes distinguish add-then-subtract from
    // rearranging the expression to subtract before adding.
    assert_eq!(
        arabic_part_day_formula(1e16, 1.0, 1e16).to_bits(),
        0.0_f64.to_bits()
    );
    assert_eq!(
        arabic_part_night_formula(1e16, 1e16, 1.0).to_bits(),
        0.0_f64.to_bits()
    );
}

#[test]
fn settings_orbs_motion_rates_and_minor_planet_numbers_are_owned_maps() {
    use AstrologicalPoint::{Eris, Haumea, Ixion, Makemake, Orcus, Quaoar, Sedna};
    let mut orbs = default_natal_point_orb_adjustments();
    assert_eq!(orbs, HashMap::from([("Sun", 1.5), ("Moon", 1.5)]));
    orbs.remove("Sun");
    assert_eq!(default_natal_point_orb_adjustments()["Sun"], 1.5);
    let mut motions = mean_daily_motions();
    assert_eq!(
        motions,
        HashMap::from([
            ("Sun", 0.9856),
            ("Moon", 13.176),
            ("Mercury", 1.383),
            ("Venus", 1.2),
            ("Mars", 0.524),
            ("Jupiter", 0.083),
            ("Saturn", 0.033),
            ("Uranus", 0.012),
            ("Neptune", 0.006),
            ("Pluto", 0.004),
        ])
    );
    motions.remove("Moon");
    assert_eq!(mean_daily_motions()["Moon"], 13.176);
    let mut tnos = tno_planet_numbers();
    assert_eq!(
        tnos,
        HashMap::from([
            (Eris, 136199),
            (Sedna, 90377),
            (Haumea, 136108),
            (Makemake, 136472),
            (Ixion, 28978),
            (Orcus, 90482),
            (Quaoar, 50000),
        ])
    );
    tnos.remove(&Eris);
    assert_eq!(tno_planet_numbers()[&Eris], 136199);
}
