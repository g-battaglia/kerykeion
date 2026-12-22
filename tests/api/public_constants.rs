//! Values of the exported Core constants exercised through a consumer crate.

use std::any::type_name_of_val;
use std::fmt::Debug;

/// Preserve the public symbol order, concrete types and debug representations.
pub(super) fn values() -> Vec<(&'static str, &'static str, String)> {
    /// Capture the compiler's type name before erasing the value's type.
    fn describe<T: Debug>(name: &'static str, value: &T) -> (&'static str, &'static str, String) {
        (name, type_name_of_val(value), format!("{value:?}"))
    }

    /// Record the fully qualified paths as seen by an external consumer.
    macro_rules! exported_constants {
        ($($constant:path),+ $(,)?) => {
            vec![$(describe(stringify!($constant), &$constant)),+]
        };
    }

    exported_constants!(
        kerykeion_core::COMPATIBILITY_TARGET,
        kerykeion_core::foundation::angles::PHASE_WINDOW_UPPER_BOUNDS,
        kerykeion_core::foundation::angles::QUARTER_HALF_WIDTH,
        kerykeion_core::foundation::angles::SYZYGY_HALF_WIDTH,
        kerykeion_core::analysis::aspects::CELESTIAL_POINT_IDS,
        kerykeion_core::analysis::aspects::MOVEMENT_DT_DAYS,
        kerykeion_core::analysis::aspects::MOVEMENT_ORB_EPSILON,
        kerykeion_core::analysis::aspects::MOVEMENT_SPEED_EPSILON,
        kerykeion_core::analysis::aspects::aliases::NATAL_WARNING,
        kerykeion_core::analysis::aspects::aliases::SYNASTRY_WARNING,
        kerykeion_core::sky::astro_cartography::ACG_PLANETS,
        kerykeion_core::backend::session::metadata::TRACE_UNAVAILABLE,
        kerykeion_core::subjects::chart_data::ANGULARITY_ORB_DEGREES,
        kerykeion_core::subjects::chart_data::CHART_ANGLES,
        kerykeion_core::subjects::chart_data::CLASSICAL_PLANETS,
        kerykeion_core::subjects::chart_data::DEFAULT_WEIGHTED_FALLBACK,
        kerykeion_core::subjects::chart_data::DEFAULT_WEIGHTED_POINT_WEIGHTS,
        kerykeion_core::subjects::chart_data::SIGN_TO_ELEMENT,
        kerykeion_core::subjects::chart_data::SIGN_TO_QUALITY,
        kerykeion_core::rendering::charts::ASPECT_GRID_STROKE,
        kerykeion_core::rendering::charts::DUAL_CHART_WIDTH,
        kerykeion_core::rendering::charts::DUAL_LAYOUT_BASE_ROWS,
        kerykeion_core::rendering::charts::DUAL_LAYOUT_COMPARISON_PADDING_PER_ROW,
        kerykeion_core::rendering::charts::DUAL_LAYOUT_ROW_HEIGHT,
        kerykeion_core::rendering::charts::EXTERNAL_VIEW_FIRST_CIRCLE,
        kerykeion_core::rendering::charts::EXTERNAL_VIEW_SECOND_CIRCLE,
        kerykeion_core::rendering::charts::EXTERNAL_VIEW_THIRD_CIRCLE,
        kerykeion_core::rendering::charts::FULL_CHART_WIDTH,
        kerykeion_core::rendering::charts::FULL_CHART_WIDTH_WITH_TABLE,
        kerykeion_core::rendering::charts::INDICATOR_GROUPING_THRESHOLD,
        kerykeion_core::rendering::charts::INFO_ROW_FIRST_Y,
        kerykeion_core::rendering::charts::INFO_ROW_LEGACY_LAST_Y,
        kerykeion_core::rendering::charts::KNOWN_GLYPH_NAMES,
        kerykeion_core::rendering::charts::MODERN_ASPECT_DEGREE_MAP,
        kerykeion_core::rendering::charts::MODERN_ASPECT_GLYPH_SCALE,
        kerykeion_core::rendering::charts::MODERN_ASPECT_ICON_COLLISION,
        kerykeion_core::rendering::charts::MODERN_ASPECT_LINE_WIDTH,
        kerykeion_core::rendering::charts::MODERN_CUSP_LANE_GUTTER,
        kerykeion_core::rendering::charts::MODERN_CUSP_MIN_SCALE,
        kerykeion_core::rendering::charts::MODERN_CUSP_RING_MARGIN,
        kerykeion_core::rendering::charts::MODERN_HOUSE_NUMBER_FONT_SIZE,
        kerykeion_core::rendering::charts::MODERN_HOUSE_TEXT_Y,
        kerykeion_core::rendering::charts::NATAL_INDICATOR_OFFSET,
        kerykeion_core::rendering::charts::PLANET_GROUPING_THRESHOLD,
        kerykeion_core::rendering::charts::SECONDARY_POINT_RADIUS_A,
        kerykeion_core::rendering::charts::SECONDARY_POINT_RADIUS_B,
        kerykeion_core::rendering::charts::SINGLE_ASPECT_GRID_X,
        kerykeion_core::rendering::charts::SINGLE_ASPECT_GRID_Y,
        kerykeion_core::rendering::charts::SINGLE_LAYOUT_BASE_POINTS,
        kerykeion_core::rendering::charts::SINGLE_WHEEL_SECOND_CIRCLE,
        kerykeion_core::rendering::charts::SINGLE_WHEEL_THIRD_CIRCLE,
        kerykeion_core::rendering::charts::SYNASTRY_CHART_WIDTH,
        kerykeion_core::rendering::charts::ULTRA_WIDE_CHART_WIDTH,
        kerykeion_core::rendering::charts::WHEEL_CENTRE_Y,
        kerykeion_core::rendering::charts::WHEEL_RADIUS,
        kerykeion_core::rendering::charts::ZODIAC_SIGN_NAMES,
        kerykeion_core::subjects::context::charts::HOUSE_FIELDS,
        kerykeion_core::backend::data_setup::BACKEND_ENV,
        kerykeion_core::backend::data_setup::EPHE_PATH_ENV,
        kerykeion_core::backend::data_setup::FETCH_TIMEOUT_SECS,
        kerykeion_core::backend::data_setup::LICENSE_PROMPT,
        kerykeion_core::backend::data_setup::SETUP_PROG,
        kerykeion_core::analysis::dominants::ANGULARITY_MAX_POINTS,
        kerykeion_core::analysis::dominants::ANGULARITY_ORB,
        kerykeion_core::analysis::dominants::ASPECT_BASE_POINTS,
        kerykeion_core::analysis::dominants::ASPECT_STRENGTH,
        kerykeion_core::analysis::dominants::ASPECT_TO_ANGLE_MULTIPLIER,
        kerykeion_core::analysis::dominants::DOMINANT_ASPECTS,
        kerykeion_core::analysis::dominants::PLANET_SPEED_TIER,
        kerykeion_core::analysis::dominants::PLANET_SPEED_TIER_DEFAULT,
        kerykeion_core::techniques::ephemeris::LARGE_SERIES_WARNING_THRESHOLD,
        kerykeion_core::techniques::ephemeris::MAX_DAYS,
        kerykeion_core::techniques::ephemeris::MAX_HOURS,
        kerykeion_core::techniques::ephemeris::MAX_MINUTES,
        kerykeion_core::foundation::exports::BEHAVIOUR_CHANGES_NOTE,
        kerykeion_core::foundation::exports::COMPATIBILITY_VERSION,
        kerykeion_core::foundation::exports::CRATE_NAME,
        kerykeion_core::foundation::exports::CRATE_VERSION,
        kerykeion_core::foundation::exports::MIGRATION_GUIDE_URL,
        kerykeion_core::foundation::exports::V5_REMOVED_NAMES,
        kerykeion_core::techniques::firdaria::DEFAULT_LIFE_CAP_YEARS,
        kerykeion_core::techniques::firdaria::JULIAN_YEAR_DAYS,
        kerykeion_core::techniques::firdaria::NODES,
        kerykeion_core::sky::fixed_stars::CONSTELLATION_NAMES,
        kerykeion_core::rendering::glyph_ink_metrics::GLYPH_INK_CENTRE,
        kerykeion_core::rendering::glyph_ink_metrics::GLYPH_INK_CENTRE_Y,
        kerykeion_core::rendering::glyph_ink_metrics::GLYPH_INK_HALF_HEIGHT,
        kerykeion_core::rendering::glyph_ink_metrics::GLYPH_INK_HALF_WIDTH,
        kerykeion_core::rendering::glyph_ink_metrics::SIGN_INK_CENTRE,
        kerykeion_core::rendering::glyph_ink_metrics::SIGN_INK_CENTRE_Y,
        kerykeion_core::rendering::glyph_ink_metrics::SIGN_INK_HALF_HEIGHT,
        kerykeion_core::rendering::glyph_ink_metrics::SIGN_INK_HALF_WIDTH,
        kerykeion_core::rendering::glyph_ink_metrics::TEXT_INK_CENTRE,
        kerykeion_core::rendering::glyph_ink_metrics::TEXT_INK_CENTRE_Y,
        kerykeion_core::rendering::glyph_ink_metrics::TEXT_INK_HALF_HEIGHT,
        kerykeion_core::rendering::glyph_ink_metrics::TEXT_INK_HALF_WIDTH,
        kerykeion_core::rendering::glyph_ink_metrics::TEXT_INK_REFERENCE_FONT_SIZE,
        kerykeion_core::rendering::glyph_metrics::BLOCK_CEILING_EM,
        kerykeion_core::rendering::glyph_metrics::MEASURED_EM,
        kerykeion_core::rendering::glyph_metrics::UNKNOWN_BLOCK_CEILING_EM,
        kerykeion_core::sky::heliacal::DEFAULT_EXTINCTION,
        kerykeion_core::sky::heliacal::DEFAULT_HUMIDITY,
        kerykeion_core::sky::heliacal::DEFAULT_PRESSURE,
        kerykeion_core::sky::heliacal::DEFAULT_TEMPERATURE,
        kerykeion_core::rendering::info_rows::DIURNALITY_ROW_CLEAR_WIDTH,
        kerykeion_core::rendering::info_rows::INFO_TEXT_FONT_SIZE,
        kerykeion_core::subjects::location::DEFAULT_GEONAMES_CACHE_EXPIRE_AFTER_DAYS,
        kerykeion_core::subjects::location::DEFAULT_TZ_STR,
        kerykeion_core::subjects::location::GEONAMES_DEFAULT_USERNAME_WARNING,
        kerykeion_core::subjects::location::GEONAMES_SEARCH_URL,
        kerykeion_core::subjects::location::GEONAMES_TIMEZONE_URL,
        kerykeion_core::sky::moon_phase::ASTRONOMICAL_UNIT_KM,
        kerykeion_core::sky::moon_phase::SYNODIC_MONTH_DAYS,
        kerykeion_core::techniques::motion::FAST_FRACTION,
        kerykeion_core::techniques::motion::SLOW_FRACTION,
        kerykeion_core::techniques::motion::STATIONARY_FRACTION,
        kerykeion_core::techniques::motion::STATION_TREND_DELTA_DAYS,
        kerykeion_core::sky::mundane_aspects::DEFAULT_ASPECTS,
        kerykeion_core::sky::mundane_aspects::DEFAULT_POINTS,
        kerykeion_core::techniques::primary_directions::ASPECT_ANGLES,
        kerykeion_core::techniques::primary_directions::DIRECTION_POINTS,
        kerykeion_core::techniques::primary_directions::ON_MERIDIAN_TOLERANCE,
        kerykeion_core::techniques::profections::HOUSE_CUSP_FIELDS,
        kerykeion_core::techniques::progressions::DEFAULT_PREDICTIVE_ORB,
        kerykeion_core::analysis::receptions::CLASSICAL_PLANET_FIELDS,
        kerykeion_core::analysis::relationship::MAJOR_ASPECTS,
        kerykeion_core::analysis::relationship::MOON_ASCENDANT_ASPECT_POINTS,
        kerykeion_core::analysis::relationship::SUN_ASCENDANT_ASPECT_POINTS,
        kerykeion_core::configuration::settings::ANGLE_CUSP_INDEX,
        kerykeion_core::configuration::settings::ARABIC_PARTS_ORDERED,
        kerykeion_core::configuration::settings::DEFAULT_CITY,
        kerykeion_core::configuration::settings::DEFAULT_HOUSE_SYSTEM,
        kerykeion_core::configuration::settings::DEFAULT_LATITUDE,
        kerykeion_core::configuration::settings::DEFAULT_LONGITUDE,
        kerykeion_core::configuration::settings::DEFAULT_NAKSHATRA_AYANAMSA,
        kerykeion_core::configuration::settings::DEFAULT_NATION,
        kerykeion_core::configuration::settings::DEFAULT_PERSPECTIVE,
        kerykeion_core::configuration::settings::DEFAULT_TIMEZONE,
        kerykeion_core::configuration::settings::DEFAULT_ZODIAC_TYPE,
        kerykeion_core::configuration::settings::DEGREES_FULL_CIRCLE,
        kerykeion_core::configuration::settings::DEGREES_HALF_CIRCLE,
        kerykeion_core::configuration::settings::DEGREES_PER_SIGN,
        kerykeion_core::configuration::settings::DISCEPOLO_SCORE_ACTIVE_ASPECTS,
        kerykeion_core::configuration::settings::FAST_FRACTION,
        kerykeion_core::configuration::settings::GEOCENTRIC_ONLY_POINTS,
        kerykeion_core::configuration::settings::LUNAR_PHASES_COUNT,
        kerykeion_core::configuration::settings::ON_CUSP_TOLERANCE_DEGREES,
        kerykeion_core::configuration::settings::OPPOSITE_PAIRS_ORDERED,
        kerykeion_core::configuration::settings::PREDICTIVE_ACTIVE_ASPECTS,
        kerykeion_core::configuration::settings::SLOW_FRACTION,
        kerykeion_core::configuration::settings::STANDARD_PLANETS_ORDERED,
        kerykeion_core::configuration::settings::STATIONARY_FRACTION,
        kerykeion_core::configuration::settings::STATION_TREND_DELTA_DAYS,
        kerykeion_core::configuration::settings::TNO_PLANETS_ORDERED,
        kerykeion_core::rendering::side_grids::BOLD_WIDTH_FACTOR,
        kerykeion_core::rendering::side_grids::CUSP_COMPARISON_GRID_GAP,
        kerykeion_core::rendering::side_grids::CUSP_COMPARISON_GRID_RIGHT_MARGIN,
        kerykeion_core::rendering::side_grids::CUSP_COMPARISON_GRID_STRIDE,
        kerykeion_core::rendering::side_grids::GAUQUELIN_X_NUDGE,
        kerykeion_core::rendering::side_grids::GRID_COLUMN_GUTTER,
        kerykeion_core::rendering::side_grids::GRID_FONT_SIZE,
        kerykeion_core::rendering::side_grids::GRID_NAME_MAX_WIDTH,
        kerykeion_core::rendering::side_grids::GRID_ROW_CONTENT_RIGHT,
        kerykeion_core::rendering::side_grids::HOUSE_COMPARISON_GRID_X_FIRST,
        kerykeion_core::rendering::side_grids::HOUSE_COMPARISON_GRID_X_SECOND,
        kerykeion_core::rendering::side_grids::HOUSE_COMPARISON_GUTTER,
        kerykeion_core::rendering::side_grids::HOUSE_COMPARISON_NAME_X,
        kerykeion_core::rendering::side_grids::HOUSE_GRID_Y,
        kerykeion_core::rendering::side_grids::MAIN_PLANET_GRID_X,
        kerykeion_core::rendering::side_grids::PLANET_GRID_Y,
        kerykeion_core::rendering::side_grids::SECONDARY_HOUSES_GRID_X,
        kerykeion_core::rendering::side_grids::SECONDARY_PLANET_GRID_X,
        kerykeion_core::rendering::side_grids::SINGLE_CUSP_COMPARISON_GRID_GAP,
        kerykeion_core::rendering::side_grids::TRANSIT_HOUSE_COMPARISON_X,
        kerykeion_core::subjects::subject::preparation::COMPONENT_PREFIX,
        kerykeion_core::subjects::subject::preparation::COMPONENT_SUFFIX,
        kerykeion_core::subjects::subject::preparation::REQUEST_CIVIL_FIELDS,
        kerykeion_core::subjects::subject::preparation::effect_warnings::AYANAMSA_PREFIX,
        kerykeion_core::subjects::subject::preparation::effect_warnings::SECT_PREFIX,
        kerykeion_core::subjects::subject::preparation::effect_warnings::SECT_SUFFIX,
        kerykeion_core::subjects::subject::preparation::effect_warnings::STARS_MESSAGE,
        kerykeion_core::foundation::time::ISO_ROUND_TRIP_DETAIL,
        kerykeion_core::foundation::time::ISO_ROUND_TRIP_LIMIT,
        kerykeion_core::techniques::transits::DEFAULT_REFINEMENT_ITERATIONS,
        kerykeion_core::foundation::utilities::TERRESTRIAL_PERSPECTIVES,
        kerykeion_core::foundation::utilities::utility_ingress::LOGGING_KEYS,
        kerykeion_core::analysis::vedic::enrichment::LEGACY_MESSAGE,
        kerykeion_core::analysis::vedic::enrichment::SELECTED_MESSAGE,
        kerykeion_core::analysis::vedic::enrichment::SIDEREAL_MESSAGE,
        kerykeion_core::techniques::zodiacal_releasing::DEFAULT_LIFE_CAP_YEARS,
        kerykeion_core::techniques::zodiacal_releasing::TROPICAL_YEAR_DAYS,
    )
}

/// Check release metadata against Cargo and all other values against the frozen fixture.
#[cfg(test)]
#[test]
fn public_constants_retain_the_packaged_types_and_values() {
    let expected: Vec<(String, String, String)> =
        serde_json::from_str(include_str!("public-constant-values.json")).unwrap();

    let actual = values();
    assert_eq!(actual.len(), expected.len());
    for ((symbol, kind, value), (expected_symbol, expected_kind, expected_value)) in
        actual.iter().zip(expected)
    {
        assert_eq!(*symbol, expected_symbol.as_str());
        assert_eq!(*kind, expected_kind.as_str(), "{symbol} type");
        // The fixture names the stable release. A prerelease must expose its
        // full SemVer suffix while retaining that release's numeric version.
        if *symbol == "kerykeion_core::foundation::exports::CRATE_VERSION" {
            let version = env!("CARGO_PKG_VERSION");
            let release = version.split(['-', '+']).next().unwrap();
            assert_eq!(format!("{release:?}"), expected_value, "{symbol} release");
            assert_eq!(*value, format!("{version:?}"), "{symbol} value");
        } else {
            assert_eq!(*value, expected_value, "{symbol} value");
        }
    }
}
