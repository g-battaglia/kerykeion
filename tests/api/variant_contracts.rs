use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use kerykeion_core::KerykeionError;
use kerykeion_core::analysis::horary::HoraryConsiderationStatus;
use kerykeion_core::analysis::vedic::enrichment::{Diagnostic, Level};
use kerykeion_core::backend::PrecisionClass;
use kerykeion_core::backend::session::ObserverCoordinate;
use kerykeion_core::configuration::settings::{
    ARABIC_PARTS_ORDERED, ArabicPartFormula, arabic_part_formula_with,
};
use kerykeion_core::foundation::enums::ZodiacType;
use kerykeion_core::foundation::points::AstrologicalPoint;
use kerykeion_core::foundation::systems::SiderealMode;
use kerykeion_core::rendering::charts::geometry_state::{WidthKind, width_by};
use kerykeion_core::reports::report::orchestration::Kind;
use kerykeion_core::sky::void_of_course::VocBody;
use kerykeion_core::subjects::chart_data::{
    PercentageAllocation, PercentageWeight, distribute_wide_percentages_to_100,
};

#[test]
fn report_kinds_keep_public_dispatch_keys_and_options() {
    let kinds = [
        (Kind::Subject, "subject", false),
        (Kind::SingleChart, "single_chart", true),
        (Kind::DualChart, "dual_chart", true),
        (Kind::MoonPhaseOverview, "moon_phase_overview", false),
        (Kind::Profections, "profections", false),
        (Kind::Firdaria, "firdaria", false),
        (Kind::HoraryIndicators, "horary_indicators", false),
        (Kind::MutualReceptions, "mutual_receptions", false),
        (Kind::Dominants, "dominants", false),
        (Kind::ZodiacalReleasing, "zodiacal_releasing", false),
    ];
    for (kind, key, takes_aspects) in kinds {
        assert_eq!(kind.key(), key);
        assert_eq!(kind.builder(), format!("_build_{key}_report"));
        assert_eq!(kind.takes_aspect_options(), takes_aspects);
    }
}

#[test]
fn chart_width_reads_only_the_selected_option_and_field() {
    let fixed = [
        (WidthKind::Single, "_DEFAULT_NATAL_WIDTH"),
        (WidthKind::Synastry, "_DEFAULT_SYNASTRY_WIDTH"),
        (WidthKind::Return, "_DEFAULT_ULTRA_WIDE_WIDTH"),
        (WidthKind::SynastryWithoutComparison, "_DEFAULT_FULL_WIDTH"),
    ];
    for (kind, field) in fixed {
        assert_eq!(
            width_by::<_, &str>(
                kind,
                || panic!("fixed width must skip the table option"),
                |selected| {
                    assert_eq!(selected, field);
                    Ok(725)
                },
            ),
            Ok(725)
        );
    }
    for kind in [WidthKind::Transit, WidthKind::ReturnWithoutComparison] {
        for (table, field) in [
            (false, "_DEFAULT_FULL_WIDTH"),
            (true, "_DEFAULT_FULL_WIDTH_WITH_TABLE"),
        ] {
            let table_reads = Cell::new(0);
            assert_eq!(
                width_by(
                    kind,
                    || {
                        table_reads.set(table_reads.get() + 1);
                        Ok(table)
                    },
                    |selected| {
                        assert_eq!(table_reads.get(), 1);
                        assert_eq!(selected, field);
                        Err::<i64, _>("missing preset")
                    },
                ),
                Err("missing preset")
            );
        }
        assert_eq!(
            width_by::<i64, _>(
                kind,
                || Err("invalid table option"),
                |_| panic!("option error must stop preset lookup"),
            ),
            Err("invalid table option")
        );
    }
}

#[test]
fn nakshatra_diagnostics_keep_their_level_and_exact_message() {
    let cases = [
        (
            Diagnostic::Sidereal {
                mode: Some(SiderealMode::Lahiri),
            },
            Level::Debug,
            "Nakshatras read straight off the sidereal longitudes (LAHIRI ayanamsa); nakshatra_ayanamsa is not consulted on a sidereal chart.",
        ),
        (
            Diagnostic::Sidereal { mode: None },
            Level::Debug,
            "Nakshatras read straight off the sidereal longitudes (None ayanamsa); nakshatra_ayanamsa is not consulted on a sidereal chart.",
        ),
        (
            Diagnostic::Legacy {
                zodiac: ZodiacType::Tropical,
            },
            Level::Warning,
            "calculate_nakshatra=True with zodiac_type='Tropical' and nakshatra_ayanamsa=None: the nakshatras are being read off longitudes that are not sidereal, so every nakshatra/pada/lord is offset by the ayanamsa (~24 deg, about two nakshatras). This is the legacy behaviour, kept only for reproducibility; pass nakshatra_ayanamsa='LAHIRI' (the default) for correct values.",
        ),
        (
            Diagnostic::Selected {
                mode: SiderealMode::Lahiri,
                zodiac: ZodiacType::Tropical,
                offset: 23.5,
            },
            Level::Info,
            "Nakshatras computed on LAHIRI-sidereal longitudes: this Tropical chart's positions were rotated by 23.500000 deg for the 27-fold division only.",
        ),
    ];
    for (diagnostic, level, message) in cases {
        assert_eq!(diagnostic.level(), level);
        assert_eq!(diagnostic.message(), message);
    }
}

#[test]
fn observer_coordinates_keep_the_distinct_longitude_bounds() {
    assert_eq!(ObserverCoordinate::Longitude.bounds(false), (-180.0, 180.0));
    assert_eq!(ObserverCoordinate::Longitude.bounds(true), (-180.0, 360.0));
    assert_eq!(ObserverCoordinate::Latitude.bounds(false), (-90.0, 90.0));
    assert_eq!(ObserverCoordinate::Latitude.bounds(true), (-90.0, 90.0));
}

#[test]
fn void_of_course_bodies_keep_the_source_order_and_native_ids() {
    let cases = [
        (VocBody::Sun, AstrologicalPoint::Sun, "Sun", 0),
        (VocBody::Moon, AstrologicalPoint::Moon, "Moon", 1),
        (VocBody::Mercury, AstrologicalPoint::Mercury, "Mercury", 2),
        (VocBody::Venus, AstrologicalPoint::Venus, "Venus", 3),
        (VocBody::Mars, AstrologicalPoint::Mars, "Mars", 4),
        (VocBody::Jupiter, AstrologicalPoint::Jupiter, "Jupiter", 5),
        (VocBody::Saturn, AstrologicalPoint::Saturn, "Saturn", 6),
    ];
    assert_eq!(VocBody::ORDERED, cases.map(|(body, _, _, _)| body));
    for (body, point, name, id) in cases {
        assert_eq!(body.point(), point);
        assert_eq!(body.name(), name);
        assert_eq!(body.body_id().0, id);
    }
}

#[test]
fn arabic_part_declarations_and_formula_keep_operand_order() {
    use ArabicPartFormula::{DayNight, Single};
    use AstrologicalPoint::{
        Ascendant, Jupiter, Moon, ParsAmoris, ParsFidei, ParsFortunae, ParsSpiritus, Saturn, Sun,
        Venus,
    };

    assert_eq!(
        ARABIC_PARTS_ORDERED,
        [
            (ParsFortunae, (Ascendant, Moon, Sun, DayNight)),
            (ParsSpiritus, (Ascendant, Sun, Moon, DayNight)),
            (ParsAmoris, (Ascendant, Venus, Sun, Single)),
            (ParsFidei, (Ascendant, Jupiter, Saturn, Single)),
        ]
    );
    let calls = RefCell::new(Vec::new());
    assert_eq!(
        arabic_part_formula_with(
            340,
            25,
            3,
            |ascendant, added| {
                calls.borrow_mut().push((ascendant, added));
                Ok::<_, &str>(ascendant + added)
            },
            |sum, subtracted| {
                calls.borrow_mut().push((sum, subtracted));
                Ok(sum - subtracted)
            },
        ),
        Ok(362)
    );
    assert_eq!(*calls.borrow(), [(340, 25), (365, 3)]);
    assert_eq!(
        arabic_part_formula_with(
            340,
            25,
            3,
            |_, _| Err("addition failed"),
            |_, _| panic!("addition error must skip subtraction"),
        ),
        Err("addition failed")
    );
    assert_eq!(
        arabic_part_formula_with(
            340,
            25,
            3,
            |a, b| Ok(a + b),
            |_, _| Err("subtraction failed")
        ),
        Err("subtraction failed")
    );
}

#[test]
fn precision_and_horary_variants_keep_their_wire_labels() {
    for (precision, label) in [
        (PrecisionClass::NumericalModel, "numerical-model"),
        (PrecisionClass::Approximate, "approximate"),
        (PrecisionClass::Mixed, "mixed"),
    ] {
        assert_eq!(precision.as_str(), label);
    }

    for (status, label) in [
        (HoraryConsiderationStatus::Favorable, "favorable"),
        (HoraryConsiderationStatus::Caution, "caution"),
        (HoraryConsiderationStatus::Neutral, "neutral"),
    ] {
        assert_eq!(status.as_str(), label);
        assert_eq!(status.to_string(), label);
        let json = format!("\"{label}\"");
        assert_eq!(serde_json::to_string(&status).unwrap(), json);
        assert_eq!(
            serde_json::from_str::<HoraryConsiderationStatus>(&json).unwrap(),
            status
        );
    }
}

#[test]
fn percentage_weights_and_allocations_preserve_numeric_domains() {
    for (hexadecimal, expected) in [
        ("0x20000000000001", "9007199254740993"),
        ("-0x20000000000001", "-9007199254740993"),
    ] {
        let PercentageWeight::Integer(integer) =
            PercentageWeight::from_hexadecimal(hexadecimal).unwrap()
        else {
            panic!("hexadecimal input must keep the integer domain");
        };
        assert_eq!(integer.to_string(), expected);
    }
    let error = PercentageWeight::from_hexadecimal("0xg")
        .err()
        .expect("invalid hexadecimal input must fail");
    assert!(matches!(error, KerykeionError::InvalidValue(_)));
    assert!(error.to_string().contains("invalid hexadecimal integer"));
    let PercentageWeight::Float(value) = PercentageWeight::Float(-0.0) else {
        panic!("expected a binary64 weight");
    };
    assert_eq!(value.to_bits(), (-0.0_f64).to_bits());

    let narrow = [
        ("a", PercentageWeight::integer(1)),
        ("b", PercentageWeight::integer(1)),
        ("c", PercentageWeight::integer(1)),
    ];
    let PercentageAllocation::Narrow(result) =
        distribute_wide_percentages_to_100(&narrow, true).unwrap()
    else {
        panic!("expected machine-width integer allocations");
    };
    assert_eq!(
        result,
        HashMap::from([("a".into(), 34), ("b".into(), 33), ("c".into(), 33)])
    );

    let wide = [
        ("large", PercentageWeight::Float(1e20)),
        ("one", PercentageWeight::Float(1.0)),
        ("negative", PercentageWeight::Float(-1e20)),
    ];
    let PercentageAllocation::Wide(result) =
        distribute_wide_percentages_to_100(&wide, true).unwrap()
    else {
        panic!("expected arbitrary-width integer allocations");
    };
    assert_eq!(
        result,
        HashMap::from([
            ("large".into(), "10000000000000000000000".into()),
            ("one".into(), "100".into()),
            ("negative".into(), "-10000000000000000000000".into()),
        ])
    );
}
