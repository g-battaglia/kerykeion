"""Direct public calls for snapshot coverage of the documented helpers."""

from dataclasses import asdict
from datetime import UTC, date, datetime, timedelta
import logging
import os
from types import SimpleNamespace

from cases import PLACE, SECOND, PythonCase, charts, model


def delegates(first):
    """Return direct calls without private runtime hooks or network data."""
    from kerykeion.utilities import core as utility

    from kerykeion.aspects import orb_utils, utils as aspects
    from kerykeion.fixed_stars import FixedStarCatalog
    from kerykeion.predictive import utils as predictive

    def adjusted_aspects():
        table = {"Sun": {"conjunction": 2.5, "*": 0.25}, "Moon": {"trine": -0.5}}
        orb_utils.validate_point_orb_adjustments(table)
        resolved = orb_utils.resolve_pair_orb_adjustments_for_aspects(
            "Sun", "Moon", table, "sum", ("conjunction", "trine", "square")
        )
        settings = [{"name": "conjunction", "degree": 0, "orb": 1.0}]
        return {
            "configured": orb_utils.has_aspect_keyed_adjustments(table),
            "wildcard": orb_utils.lookup_point_adjustment(table["Sun"], "trine"),
            "no_override": orb_utils.lookup_point_adjustment(table["Moon"], "square"),
            "resolved": resolved,
            "unconfigured": orb_utils.resolve_pair_orb_adjustment("Pluto", "Venus", table),
            "near_zero": aspects.get_aspect_from_two_points(settings, 359.5, 1.15, resolved),
            "direction": aspects.calculate_aspect_movement(359.5, 1.15, 0.0, 0.9, -0.1),
        }

    def house_geometry():
        equal = [float(index * 30) for index in range(12)]
        crowded = equal.copy()
        crowded[2] = crowded[1]
        return {
            "equal": utility.house_spans(equal),
            "reverse": utility.house_spans(equal[:1] + equal[:0:-1]),
            "division": [utility.cusps_are_a_house_division(cusps) for cusps in (equal, crowded)],
            "coincident": utility.coincident_cusp_groups(crowded),
            "identities": utility.angle_house_identities(equal, 0.0, 270.0),
            "opposition": utility.angular_separation(359.5, 179.5),
            "boundary": [utility.validate_latitude(-90.0), utility.validate_longitude(180.0)],
            "signed_duration": utility.format_timedelta_hhmm(timedelta(seconds=-91)),
            "bce": utility.extract_year_from_iso("-0440-03-15T12:30:00"),
        }

    def predictive_inputs():
        subject = first()
        selected = ("Sun", "Moon", "Venus")
        return {
            "stored_defaults": subject.get("unknown_observation", "unavailable"),
            "active": aspects.get_active_points_list(subject, list(selected)),
            "intersection": utility.find_common_active_points(["Sun", "Moon", "Venus", "Sun"], ["Venus", "Sun"]),
            "projected": predictive.gather_active_points(subject, selected),
            "settings": predictive.build_aspect_settings(2.5, ("trine", "conjunction")),
            "date_only": [predictive.is_iso_date_only(value) for value in ("2000-01-01", "2000-01-01T00:00:00")],
            "bounds": predictive.validate_julian_bounds(2451547.0, 2451545.0),
            "components": predictive.jd_to_ymd_hms(2451545.0),
        }

    def catalog():
        stars = FixedStarCatalog.list_all()
        return {
            "count": FixedStarCatalog.count(),
            "slugs": sorted(FixedStarCatalog.known_slugs()),
            "sirius": FixedStarCatalog.find("sirius"),
            "known_alias": FixedStarCatalog.is_known_name("Alpha-Centauri"),
            "unknown_alias": FixedStarCatalog.is_known_name("unknown-fixture"),
            "stars": stars,
        }

    for name, operation in (
        ("aspect-adjustments", adjusted_aspects),
        ("house-geometry", house_geometry),
        ("predictive-inputs", predictive_inputs),
        ("fixed-star-catalog", catalog),
    ):
        yield model(f"utility/delegates/{name}", operation)

    from dataclasses import asdict
    from datetime import datetime
    from functools import partial
    import kerykeion as k
    from cases import PythonCase
    from kerykeion.charts.drawer import get_chart_renderer, truncate_to_width
    from kerykeion.charts.spreading import isotonic_non_decreasing, spread_around_wheel
    from kerykeion.charts.svg_metadata import parse_chart_points, parse_indicators, point_state_attributes
    from kerykeion.context import serializer

    def native_svg_metadata(style):
        subject = first()
        chart = k.ChartDataFactory.create_natal_chart_data(subject)
        drawer = k.ChartDrawer(chart)
        svg = drawer.generate_svg_string(style=style)
        return {
            "points": [asdict(point) for point in parse_chart_points(svg)],
            "indicators": [asdict(indicator) for indicator in parse_indicators(svg)],
            "state": point_state_attributes(subject.mercury),
        }

    def label_geometry():
        drawer = k.ChartDrawer(k.ChartDataFactory.create_natal_chart_data(first()))
        renderer = get_chart_renderer("Natal", drawer)
        return {
            "isotonic": isotonic_non_decreasing([4, 2, 1, 7, 5]),
            "uniform": spread_around_wheel([358.0, 0.0, 1.0, 110.0], 5),
            "variable": spread_around_wheel([358.0, 0.0, 1.0, 110.0], 1, [1.0, 4.0, 1.0, 2.0]),
            "trimmed": truncate_to_width("Córdoba & São Paulo", 50.0),
            "initial_width": renderer.get_initial_width(),
            "base_width": renderer.get_width_without_comparison(),
            "minimum_width": renderer.get_minimum_width(640.0),
            "dual": renderer.is_dual_wheel(),
            "comparison_point_label": renderer.get_comparison_point_label(),
            "comparison_cusp_label": renderer.get_comparison_cusp_label(),
        }

    def transit_series():
        factory = k.EphemerisDataFactory(
            datetime(2020, 1, 1), datetime(2020, 1, 1, 8),
            step_type="hours", step=4, lat=51.5, lng=0, tz_str="Etc/UTC",
        )
        return k.TransitsTimeRangeFactory(first(), factory.get_ephemeris_data_as_astrological_subjects()).get_transit_moments()

    for style in ("classic", "modern"):
        yield model(f"utility/delegates/svg-metadata-{style}", native_svg_metadata, style)
    yield model("utility/delegates/label-geometry", label_geometry)
    for name, operation, value in (
        ("midpoints", serializer.midpoints_to_context, lambda: k.MidpointFactory.compute(first())),
        ("moon-phase", serializer.moon_phase_overview_to_context, lambda: k.MoonPhaseDetailsFactory.from_subject(first())),
        ("solar-arc", serializer.solar_arc_to_context, lambda: k.SolarArcFactory.compute(first(), target_year=2020)),
        ("transit-moment", serializer.transit_moment_to_context, lambda: transit_series().transits[0]),
        ("transit-series", serializer.transits_time_range_to_context, transit_series),
    ):
        def serialize(operation, value):
            return {"context.xml": operation(value()).encode()}

        yield PythonCase(f"context/delegates/{name}", partial(serialize, operation, value))


def helpers(first):
    import kerykeion as k
    from kerykeion.astrological_subject.factory import ChartConfiguration, LocationData
    from kerykeion.charts import drawer, utils as chart
    from kerykeion.context import serializer
    from kerykeion.dominants import utils as dominants
    from kerykeion.house_comparison import utils as overlays

    def second():
        return k.AstrologicalSubjectFactory.from_birth_data(**SECOND)

    def input_configuration():
        frame = ChartConfiguration(zodiac_type="Sidereal")
        frame.validate()
        location = LocationData(city="Córdoba", lat=-31.4, lng=295.8, tz_str="Etc/UTC")
        location.prepare_for_calculation()
        return {
            "frame": asdict(frame),
            "location": asdict(location),
        }

    def dominant_geometry():
        subject = first()
        return {
            "division": asdict(dominants.zodiac_breakdown(-0.2)),
            "angles": dominants.angle_degrees(subject),
            "cusps": dominants.house_cusps(subject),
            "planets": dominants.scoring_planets(subject),
            "fortune": dominants.part_of_fortune_degree(subject),
            "rulers": dominants.sign_ruler("Tau"),
            "signs_ruled": dominants.rulers_inverse(),
            "tropical": dominants.to_subject_zodiac(12.375, subject),
        }

    def house_geometry():
        natal, partner = first(), second()
        return {
            "points": overlays.calculate_points_in_reciprocal_houses(natal, partner, ["Sun", "Moon", "Venus"]),
            "cusps": overlays.calculate_cusps_in_reciprocal_houses(natal, partner),
        }

    def label_geometry():
        offsets = drawer.VerticalOffsetsConfig()
        offsets.shift_bottom_anchored_elements(13.0)
        offsets.shift_top_elements(-4.0)
        return {
            "text": chart.escape_svg_text('São Paulo <6° & "Clouds">'),
            "abbreviated": chart.abbreviate_point_name("Ecliptic Longitude", 36.0),
            "location": chart.format_location_string("Córdoba, Andalucía, España", 19),
            "civil": chart.format_datetime_with_timezone("2020-06-05T05:10:00-03:00"),
            "angles": [chart.degree_difference(355.0, 5.0), chart.degree_sum(355.0, 5.0)],
            "degree_formats": [chart.convert_decimal_to_degree_string(29.99999, style) for style in ("1", "2", "3")],
            "coordinates": [chart.convert_latitude_coordinate_to_string(-31.4, "N", "S"), chart.convert_longitude_coordinate_to_string(12.5, "E", "W")],
            "hours": [chart.hms_to_decimal_hours(1, 23, 45), chart.timedelta_to_decimal_hours(timedelta(days=-1, seconds=17))],
            "geometry": [chart.wheel_x(11, 58.0, 15.0), chart.wheel_y(11, 58.0, 15.0), chart.label_separation_degrees(30.0, 110.0)],
            "widths": [chart.planet_grid_column_width(["Mars", "Córdoba"], True), chart.gauquelin_column_width(True)],
            "offsets": offsets.to_dict(),
            "moon": chart.calculate_moon_phase_chart_params(345.0),
        }

    def svg_geometry():
        return {name: content.encode() for name, content in {
            "background.svg": chart.draw_background_circle(230, "#fff", "#333"),
            "first.svg": chart.draw_first_circle(230, "#333", "Natal", 20),
            "second.svg": chart.draw_second_circle(230, "#333", "none", "Natal", 35),
            "third.svg": chart.draw_third_circle(230, "#333", "none", "Natal", 45),
            "degree.svg": chart.draw_degree_ring(230, 20, 230.5, "#258"),
            "transit-step.svg": chart.draw_transit_ring_degree_steps(230, 23.5),
            "transit-ring.svg": chart.draw_transit_ring(230, "#fff", "#333"),
            "moon.svg": chart.make_lunar_phase(265.5, -31.4),
        }.items()}

    def concrete_context():
        natal, partner = first(), second()
        single = k.ChartDataFactory.create_natal_chart_data(natal)
        dual = k.ChartDataFactory.create_synastry_chart_data(natal, partner, include_house_comparison=True)
        comparison = dual.house_comparison
        return {name: content.encode() for name, content in {
            "point.xml": serializer.kerykeion_point_to_context(natal.sun),
            "lunar-phase.xml": serializer.lunar_phase_to_context(natal.lunar_phase),
            "aspect.xml": serializer.aspect_to_context(dual.aspects[0], is_synastry=True),
            "overlay.xml": serializer.point_in_house_to_context(comparison.first_points_in_second_houses[0]),
            "houses.xml": serializer.house_comparison_to_context(comparison),
            "element.xml": serializer.element_distribution_to_context(single.element_distribution),
            "quality.xml": serializer.quality_distribution_to_context(single.quality_distribution),
            "subject.xml": serializer.astrological_subject_to_context(natal),
            "natal.xml": serializer.single_chart_data_to_context(single),
            "synastry.xml": serializer.dual_chart_data_to_context(dual),
        }.items()}

    yield model("utility/explicit/settings-and-location", input_configuration)
    yield model("utility/explicit/dominant-geometry", dominant_geometry)
    yield model("utility/explicit/house-overlays", house_geometry)
    yield model("utility/explicit/chart-label-geometry", label_geometry)
    yield PythonCase("svg/explicit/geometry-helpers", svg_geometry)
    yield PythonCase("context/explicit/model-serializers", concrete_context)


def timing(first):
    from kerykeion.moon_phase_details import utils as moon
    from kerykeion.planetary_hours import utils as hours
    from kerykeion.settings import translations
    from kerykeion.settings import chart_defaults, config_constants
    from kerykeion.sun_times import utils as sun
    from kerykeion.utilities import core as utility

    def as_iso_dict(value):
        return {
            name: item.isoformat() if isinstance(item, datetime) else item.total_seconds() if isinstance(item, timedelta) else item
            for name, item in asdict(value).items()
        }

    def degrees():
        subject = first()
        cusps = [float(index * 30) for index in range(12)]
        utility.require_same_frame(subject, subject)
        return {
            "catalog_id": utility.get_number_from_name("Venus"),
            "point": utility.get_kerykeion_point_from_degree(119.99, "Mars", "AstrologicalPoint"),
            "arc": utility.is_point_between(355.0, 5.0, 2.0),
            "cusp": utility.angle_is_its_cusp(90.0, cusps, 3),
            "house": utility.get_planet_house(89.99, cusps),
            "house_name": utility.get_house_name(6),
            "house_number": utility.get_house_number("Tenth_House"),
            "houses": utility.get_houses_list(subject),
            "available": utility.get_available_astrological_points_list(subject),
            "polar": utility.check_and_adjust_polar_latitude(70.0),
            "terrestrial": utility.has_terrestrial_frame(subject),
            "sect": utility.resolve_sect_is_diurnal(subject),
            "degrees": utility.format_absolute_degrees(15.125, 3),
            "inline_css": utility.inline_css_variables_in_svg('<svg><style>:root{--accent:#fe7}</style><circle fill="var(--accent)"/></svg>'),
        }

    def civil():
        subject = first()
        zone = sun.resolve_timezone("Europe/Rome")
        naive = datetime(1890, 1, 15, 11, 12, 13)
        utc = datetime(1890, 1, 15, 10, 4, 33, tzinfo=UTC)
        return {
            "lmt_to_local": utility.utc_to_local_with_longitude_lmt(utc, zone, longitude=12.5).isoformat(),
            "local_from_lmt": utility.localize_naive_with_longitude_lmt(naive, zone, longitude=12.5).isoformat(),
            "birth": utility.resolve_subject_birth_datetime(subject).isoformat(),
            "birth_local": utility.resolve_subject_local_moment(subject),
            "ancient": utility.format_ancient_iso(-200, 3, 5, 5.5, 2.0),
            "display": utility.format_iso_display("2024-06-05T05:10:00-03:00", "%Y-%m-%d %H:%M [%z]"),
        }

    def sun_and_hours():
        place = (41.9, 12.5)
        zone = sun.resolve_timezone("Europe/Rome")
        current = sun.compute_sun_events(2024, 3, 20, *place, zone)
        following = sun.compute_sun_events(2024, 3, 21, *place, zone)
        ruler = hours.weekday_ruler(date(2024, 3, 20))
        return {
            "sun": as_iso_dict(current),
            "twilight": as_iso_dict(sun.compute_twilight_events(2024, 3, 20, *place, zone)),
            "local": sun.localize_datetime(2024, 3, 20, 12, 30, tz=zone).isoformat(),
            "utc": sun.julian_day_to_utc(sun.local_midnight_julian_day(2024, 3, 20, zone)).isoformat(),
            "hours": hours.build_hours(current.sunrise, current.sunset, following.sunrise, ruler),
        }

    def phase_and_horizon():
        jd = 2460389.5
        place = (41.9, 12.5)
        solar = moon.compute_next_solar_eclipse_jd(jd)
        lunar = moon.compute_next_lunar_eclipse_jd(jd)
        return {
            "sun": moon.compute_sun_position(jd, *place),
            "transit": moon.compute_sun_transit_ephe(jd, *place),
            "moon_horizon": moon.compute_rise_set_ephe(jd, *place),
            "sun_horizon": moon.compute_sun_rise_set_ephe(jd, *place),
            "phase": moon.compute_lunar_phase_jd(jd, 180.0),
            "solar": [solar, moon.describe_solar_eclipse_type(solar[0])],
            "lunar": [lunar, moon.describe_lunar_eclipse_type(lunar[0])],
            "gmst": moon.greenwich_mean_sidereal_time(jd),
            "horizontal": moon.equatorial_to_horizontal(123.4, -15.75, jd, *place),
            "iso": moon.safe_parse_iso_datetime("2024-03-20T01:00:00+01:00").isoformat(),
        }

    def translations_and_presentation():
        overrides = {"IT": {"planets": {"Sun": "Sole modificato"}}}
        local, fallback = translations.load_language_pair("IT", overrides)
        all_languages = translations.load_language_settings(overrides)
        return {
            "sun": translations.get_translations("planets.Sun", "missing", language_dict=local, fallback_dict=fallback),
            "not_present": translations.get_translations("nonexistent.entry", "missing", language="IT"),
            "languages": sorted(all_languages),
            "glyph": chart_defaults.resolve_glyph_id("Mean_North_Lunar_Node"),
            "visible_text": [config_constants.has_visible_text(text) for text in ("", " ", "à")],
            "diurnal": config_constants.subject_states_a_diurnality(first()),
        }

    yield model("utility/explicit/degree-and-point-helpers", degrees)
    yield model("utility/explicit/civil-moment-helpers", civil)
    yield model("sky/explicit/sun-and-hour-helpers", sun_and_hours)
    yield model("sky/explicit/phase-and-horizon-helpers", phase_and_horizon)
    yield model("utility/explicit/translation-lookup", translations_and_presentation)


def renderers(first):
    import kerykeion as k
    from kerykeion.charts import drawer
    from kerykeion.dominants import (
        AlmutenFigurisStrategy,
        BaseDominantStrategy,
        BreakdownItem,
        Category,
        DominantsConfig,
        ElementalBalanceStrategy,
        ModernDominantStrategy,
    )
    from kerykeion.dominants.utils import prenatal_syzygy

    def second():
        return k.AstrologicalSubjectFactory.from_birth_data(**SECOND)

    def strategy_results():
        subject = first()
        settings = DominantsConfig(include_score_breakdown=True)
        built = BaseDominantStrategy().build_model(
            categories={"planets": Category({"Sun": 7.0, "Moon": 5.0}, {"Sun"})},
            breakdown=[BreakdownItem("planets", "Sun", "sample", 7.0)],
        )
        syzygy = prenatal_syzygy(subject)
        return {
            "modern": ModernDominantStrategy().compute(subject, settings),
            "elemental": ElementalBalanceStrategy().compute(subject, settings),
            "almuten": AlmutenFigurisStrategy().compute(subject, settings),
            "custom": built,
            "syzygy": asdict(syzygy) if syzygy is not None else None,
        }

    def single_return():
        subject = first()
        returned = k.PlanetaryReturnFactory(subject, **PLACE).next_return_from_year(2020, "Solar")
        return k.ChartDataFactory.create_single_wheel_return_chart_data(returned)

    def renderer_output(chart_factory):
        data = chart_factory()
        model_drawer = k.ChartDrawer(data)
        renderer = drawer.get_chart_renderer(data.chart_type, model_drawer)
        fragments = {}
        renderer.render(fragments)
        return {
            "kind": data.chart_type,
            "initial_width": renderer.get_initial_width(),
            "without_comparison": renderer.get_width_without_comparison(),
            "minimum_width": renderer.get_minimum_width(640.0),
            "has_two_wheels": renderer.is_dual_wheel(),
            "point_label": renderer.get_comparison_point_label(),
            "cusp_label": renderer.get_comparison_cusp_label(),
            "fragments": dict(sorted(fragments.items())),  # Template slots are addressed by name.
        }

    def base_configuration():
        subject = first()
        data = k.ChartDataFactory.create_natal_chart_data(subject)
        handle = k.ChartDrawer(data)
        builder = drawer.InfoSectionBuilder(handle)
        extra = {}
        builder.build_lunar_phase_info(extra, subject)
        builder.refit_perspective_to_landing(extra, subject, 3)
        return {
            "dimensions": asdict(drawer.ChartDimensionsConfig()),
            "radii": asdict(drawer.CircleRadiiConfig()),
            "positions": asdict(drawer.GridPositionsConfig()),
            "zodiac": builder.build_zodiac_info(),
            "ayanamsa": builder.zodiac_row_carries_an_ayanamsa(),
            "domification": builder.build_domification_info(),
            "houses": builder.build_houses_system_info(subject),
            "perspective": builder.build_perspective_info(subject),
            "diurnality": builder.build_diurnality_info(subject),
            "dual_diurnality": builder.build_dual_diurnality_info((subject, "Ada"), (second(), "Grace")),
            "score": builder.build_relationship_score_info(),
            "extra": extra,
        }

    available = charts(k, first, second)
    yield model("analysis/explicit/dominant-strategy-hooks", strategy_results)
    yield model("svg/explicit/renderer-configuration", base_configuration)
    for key in ("natal", "synastry", "transit", "composite", "solar-return", "dual"):
        yield model(f"svg/explicit/renderer-{key}", renderer_output, available[key])
    yield model("svg/explicit/renderer-single-return", renderer_output, single_return)


def backend(first):
    import kerykeion as k
    from kerykeion.astrological_subject import factory as subjects
    from kerykeion.ephemeris_backend import backend as ephe
    from kerykeion.moon_phase_details import utils as moon
    from kerykeion.aspects.utils import difdeg2n
    from kerykeion.mundane_aspects import utils as mundane
    from kerykeion.motion import classify_motion_state
    from kerykeion.planetary_phenomena.factory import classify_solar_phase
    from kerykeion.predictive import utils as predictive
    from kerykeion.schemas.models import SolarPhaseThresholdsModel
    from kerykeion.settings import load_settings_mapping
    from kerykeion.settings.config_constants import return_label_keys
    from kerykeion.vedic.nakshatra_data import get_dasha_lord
    from kerykeion.void_of_course_moon import utils as void

    def as_json(value):
        if isinstance(value, datetime):
            return value.isoformat()
        if isinstance(value, dict):
            return {key: as_json(item) for key, item in value.items()}
        return value

    def backend_errors():
        errors = [
            ephe.ConfigurationError("Missing sample setting", "configuration", "Specify it"),
            ephe.CoordinateError("Latitude outside range", "latitude", 95, -90, 90),
            ephe.UnknownBodyError("Unknown target", 99999),
            ephe.IllegalBodyError("Target cannot be computed", "Unknown"),
            ephe.StarNotFoundError("Catalog name missing", "Alfa Test", "name"),
            ephe.SPKRequiredError("Extended data required", 99999, "Example"),
            ephe.SPKRequiredError.for_body(99999, "Example", "99999"),
        ]
        return [{"class": type(error).__qualname__, "message": str(error)} for error in errors]

    def config_and_houses():
        jd, latitude, longitude = 2460389.5, 65.5, 12.5
        config = ephe.EphemerisSessionConfig(zodiac_type="Sidereal", sidereal_mode="LAHIRI")
        ephe.reset_ephemeris_session()
        flags_selected = moon.configure_ephemeris_path()
        with subjects.ephemeris_context(os.environ.get("KERYKEION_EPHE_PATH", ""), subjects.ChartConfiguration(), longitude, latitude) as subject_flags:
            with subjects.ephemeris_trace() as subject_trace:
                ordinary = ephe.houses_ex2_with_polar_fallback(jd, latitude, longitude, b"P", subject_flags)
        with ephe.ephemeris_session(zodiac_type="Sidereal", sidereal_mode="LAHIRI") as flags:
            with ephe.ephemeris_trace() as trace:
                detailed = ephe.houses_ex2_with_polar_fallback_ex(jd, latitude, longitude, b"P", flags)
                ring = ephe.houses_ring_with_polar_fallback(jd, latitude, longitude, b"P", flags)
        return {"configuration": asdict(config), "path_flags": flags_selected, "flags": flags,
                "subject_trace": subject_trace is not None, "trace": trace is not None,
                "plain": ordinary, "detailed": detailed, "ring": asdict(ring)}

    def scalar_controls():
        thresholds = SolarPhaseThresholdsModel()
        settings = load_settings_mapping({"IT": {"planets": {"Sun": "Caso"}}})
        return {"motion": [classify_motion_state("Mercury", speed) for speed in (None, -1.0, 0.0, 1.0)],
                "solar_phases": [classify_solar_phase(angle, thresholds) for angle in (0.0, 0.2833, 8.5, 17.0)],
                "dasha_lords": [get_dasha_lord(index) for index in range(27)],
                "jd": predictive.validate_julian_day(2460389.5), "utc": predictive.jd_to_iso_utc(2460389.5),
                "return_label": return_label_keys(SimpleNamespace(return_type="Solar")),
                "settings": settings["language_settings"]["IT"]["planets"]["Sun"]}

    def direct_searches():
        jd = 2460389.5
        date = datetime(2024, 3, 20, 1, tzinfo=UTC)
        with ephe.ephemeris_session() as flags:
            events = mundane.scan_mundane_aspects(jd, jd + 7.0, [("Sun", ephe.ephe.SUN), ("Moon", ephe.ephe.MOON)], [("opposition", 180.0)], flags)
        with ephe.ephemeris_session() as flags:
            moment = void.compute_void_of_course(date, flags)
            windows = void.compute_void_windows(jd, jd + 3.0, flags)
        return {"aspects": [asdict(event) for event in events],
                "void": as_json(asdict(moment)), "windows": [as_json(asdict(event)) for event in windows],
                "geometry": difdeg2n(359.75, 0.125)}

    def empty_searches():
        jd = 2460389.5
        return {"heliacal": k.HeliacalFactory().search_events(jd, (12.5, 41.9, 0.0), count=0),
                "local_occultations": k.OccultationFactory().search_local(jd, "Mars", 41.9, 12.5, count=0)}

    for name, operation in (
        ("exception-records", backend_errors),
        ("configuration-and-houses", config_and_houses),
        ("scalar-controls", scalar_controls),
        ("direct-event-searches", direct_searches),
        ("zero-count-searches", empty_searches),
    ):
        yield model(f"utility/explicit/{name}", operation)


def svg_fragments(first):
    import kerykeion as k
    from kerykeion.aspects.utils import planet_id_decoder
    from kerykeion.charts import draw_modern, drawer, utils as chart
    from kerykeion.charts.draw_planets import draw_planets
    from kerykeion.charts.svg_metadata import ChartPointTag, IndicatorTag
    from kerykeion.composite_subject import factory as composition
    from kerykeion.schemas.settings_models import KerykeionLanguageCelestialPointModel
    from kerykeion.settings.chart_defaults import (
        DEFAULT_CELESTIAL_POINTS_SETTINGS, DEFAULT_CHART_ASPECTS_SETTINGS,
        build_dynamic_fixed_star_settings, build_dynamic_midpoint_settings,
    )
    from kerykeion.utilities.core import get_houses_list

    def second():
        return k.AstrologicalSubjectFactory.from_birth_data(**SECOND)

    names = ["Sun", "Moon", "Mercury", "Venus", "Mars"]
    settings = [dict(row, is_active=True) for row in DEFAULT_CELESTIAL_POINTS_SETTINGS if row["name"] in names]
    aspects = DEFAULT_CHART_ASPECTS_SETTINGS
    labels = KerykeionLanguageCelestialPointModel.model_validate({name: name for name in KerykeionLanguageCelestialPointModel.model_fields})

    def input_points(natal):
        points = [natal[name.lower()] for name in names]
        solar = k.ChartDataFactory.create_natal_chart_data(natal, active_points=names)
        return points, [aspect.model_dump() for aspect in solar.aspects]

    def wheel_fragments():
        natal, partner = first(), second()
        cusps = get_houses_list(natal)
        secondary_houses = get_houses_list(partner)
        first_points, first_aspects = input_points(natal)
        second_points, _ = input_points(partner)
        dual = k.ChartDataFactory.create_synastry_chart_data(natal, partner, active_points=names)
        pair_aspects = [aspect.model_dump() for aspect in dual.aspects]
        asc, dsc = cusps[0].abs_pos, cusps[6].abs_pos
        return {name: content.encode() for name, content in {
            "natal-modern.svg": draw_modern.draw_modern_horoscope(first_points, cusps, first_aspects, dsc, settings, aspects),
            "dual-modern.svg": draw_modern.draw_modern_dual_horoscope(first_points, cusps, second_points, pair_aspects, dsc, settings, aspects),
            "planet-ring.svg": draw_planets(240, first_points, settings, 120, asc, dsc, "Natal"),
            "house-ring.svg": chart.draw_house_sectors(240, cusps, 24, 120, "Natal"),
            "cusp-labels.svg": chart.draw_houses_cusps_and_text_number(240, cusps, '#888', '#822', '#222', '#266', '#644', 18, 120, 'Transit', secondary_houses, '#999'),
            "aspect-line.svg": chart.draw_aspect_line(240, 120, dual.aspects[0], "#888", dsc),
            "zodiac.svg": chart.draw_zodiac_slice(0, "Natal", dsc, 6, 240, "fill:#aaa", "Lib"),
            "gauquelin.svg": chart.draw_gauquelin_sectors(240, 36, 72, dsc),
            "gauquelin-hit-areas.svg": chart.draw_gauquelin_sector_hit_areas(240, 36, 72, dsc),
        }.items()}

    def table_fragments():
        natal, partner = first(), second()
        first_points, first_aspects = input_points(natal)
        second_points, _ = input_points(partner)
        dual = k.ChartDataFactory.create_synastry_chart_data(natal, partner, active_points=names)
        pair_aspects = [aspect.model_dump() for aspect in dual.aspects]
        comparison = dual.house_comparison
        return {name: content.encode() for name, content in {
            "aspects.svg": chart.draw_aspect_grid("#777", settings, first_aspects, aspects_settings=aspects),
            "pair-aspects.svg": chart.draw_transit_aspect_grid("#777", settings, pair_aspects, aspects_settings=aspects),
            "pair-aspect-list.svg": chart.draw_transit_aspect_list("Comparison", pair_aspects, labels, aspects),
            "main-houses.svg": chart.draw_main_house_grid(get_houses_list(natal)),
            "secondary-houses.svg": chart.draw_secondary_house_grid(get_houses_list(partner)),
            "main-planets.svg": chart.draw_main_planet_grid("Natal", natal.name, first_points, "Transit", labels),
            "secondary-planets.svg": chart.draw_secondary_planet_grid("Transit", partner.name, second_points, "Transit", labels),
            "gauquelin.svg": chart.draw_gauquelin_unified_grid(first_points, celestial_point_language=labels),
            "house-comparison.svg": chart.draw_house_comparison_grid(comparison, labels, names),
            "single-house-comparison.svg": chart.draw_single_house_comparison_grid(comparison, labels, names),
            "cusp-comparison.svg": chart.draw_cusp_comparison_grid(comparison, labels),
            "single-cusp-comparison.svg": chart.draw_single_cusp_comparison_grid(comparison, labels),
        }.items()}

    def projected_values():
        natal, partner = first(), second()
        first_cusps, second_cusps = ([point.abs_pos for point in get_houses_list(subject)] for subject in (natal, partner))
        frame, cusps, valid = composition.composite_frame(first_cusps, second_cusps, (first_cusps[0], first_cusps[9]), (second_cusps[0], second_cusps[9]))
        profile = draw_modern.ClusterProfile(0.13, 2.3, 0.06, 1.5, 1.1, 10.1, 14.2, 17.8, 21.7, 25.9, 6.5)
        info = drawer.InfoSectionBuilder(k.ChartDrawer(k.ChartDataFactory.create_natal_chart_data(natal)))
        return {
            "id": planet_id_decoder(settings, "Mars"),
            "element": chart.calculate_element_points(settings, names, natal),
            "quality": chart.calculate_quality_points(settings, names, natal),
            "dual_element": chart.calculate_synastry_element_points(settings, names, natal, partner),
            "dual_quality": chart.calculate_synastry_quality_points(settings, names, natal, partner),
            "frame": [frame, cusps, valid],
            "cusps": composition.composite_house_cusps(first_cusps, second_cusps),
            "placement": composition.place_on_composite_frame(natal.sun.abs_pos, partner.sun.abs_pos, frame),
            "stars": build_dynamic_fixed_star_settings(["Sirius", "Sun"], settings),
            "midpoints": build_dynamic_midpoint_settings(["Sun_Moon_Midpoint"], settings),
            "cluster": [profile.scale_config(), profile.planet_y_config(), profile.indicator_config()],
            "glyph_width": draw_modern.estimate_text_width("Córdoba", 10.0),
            "info_width": drawer.info_row_clear_width(3, 12.0),
            "info": [info.build_location_coordinates(natal.lat, natal.lng), info.build_lunar_phase_info_line(natal)],
            "labels": [chart.get_decoded_kerykeion_celestial_point_name("Mars", labels), draw_modern.motion_marker(natal.mercury, True), chart.out_of_bounds_badge_svg(natal.mercury, "#333")],
            "collapsed": chart.separate_collapsed_wedges([15.0, 15.0, *map(float, range(75, 346, 30))], [0.0, 60.0, *([30.0] * 10)], [False] * 12, 1.0),
            "point_tag": asdict(ChartPointTag("mars", "0", 24.5, "Tau", 10.0, False)),
            "indicator_tag": asdict(IndicatorTag("mars", "0", 25.0)),
        }

    def base_renderer():
        natal = k.ChartDrawer(k.ChartDataFactory.create_natal_chart_data(first(), active_points=names))
        renderer = drawer.BaseChartRenderer(natal)
        results = {}
        for name in ("setup_circles", "setup_aspects", "setup_info_sections", "setup_grids", "render"):
            fields = {}
            try:
                getattr(renderer, name)(fields)
            except NotImplementedError as error:
                results[name] = {"type": type(error).__qualname__, "message": str(error)}
            else:
                results[name] = dict(sorted(fields.items()))
        return results

    yield PythonCase("svg/explicit/wheel-fragments", wheel_fragments)
    yield PythonCase("svg/explicit/table-fragments", table_fragments)
    yield model("svg/explicit/projection-inputs", projected_values)
    yield model("svg/explicit/base-renderer", base_renderer)


def records(first):
    import kerykeion as k
    from kerykeion.charts.drawer import ProgressionChartRenderer
    from kerykeion.dominants import BaseDominantStrategy, DominantStrategy, DominantsConfig
    from kerykeion.dominants.utils import SyzygyInfo, ZodiacPosition
    from kerykeion.ephemeris_backend import HouseRing
    from kerykeion.mundane_aspects.utils import MundaneAspectEvent
    from kerykeion.sun_times.utils import SunEvents, TwilightEvents
    from kerykeion.utilities import setup_logging
    from kerykeion.void_of_course_moon.utils import AspectEvent, VoidOfCourseResult, VoidWindow

    def as_json(value):
        if isinstance(value, datetime):
            return value.isoformat()
        if isinstance(value, timedelta):
            return value.total_seconds()
        if isinstance(value, dict):
            return {key: as_json(item) for key, item in value.items()}
        return value

    def constructors():
        dawn = datetime(2024, 3, 20, 6, 12, 30, tzinfo=UTC)
        noon, dusk = dawn + timedelta(hours=6), dawn + timedelta(hours=12)
        aspect = AspectEvent("Mars", "Trine", 120.0, noon)
        return {key: as_json(asdict(value)) for key, value in {
            "position": ZodiacPosition("Ari", 0, 12.5, "Fire", "Cardinal"),
            "syzygy": SyzygyInfo(12.5, "New", 2451545.0),
            "rings": HouseRing([30.0 * index for index in range(12)], [0.0, 270.0, *([0.0] * 8)], [0.0] * 12, [0.0] * 10),
            "mundane": MundaneAspectEvent("Sun", "Moon", "trine", 120.0, 2451545.0),
            "sun": SunEvents(dawn, dusk, noon, dusk - dawn, False, False),
            "twilight": TwilightEvents(dawn, dusk, dawn, dusk, None, dusk),
            "void_aspect": aspect,
            "void_window": VoidWindow(4, 5, noon, dusk, aspect),
            "void_moment": VoidOfCourseResult(True, 4, 5, dusk, noon, dusk, aspect, None),
        }.items()}

    def public_extensions():
        primary, progressed = first(), k.AstrologicalSubjectFactory.from_birth_data(**SECOND)
        handle = k.ChartDrawer(k.ChartDataFactory.create_progression_chart_data(primary, progressed))
        renderer = ProgressionChartRenderer(handle)
        template = {}
        renderer.render(template)
        base = BaseDominantStrategy()
        try:
            base.compute(primary, DominantsConfig())
        except NotImplementedError as error:
            refusal = [type(error).__qualname__, str(error)]
        else:
            raise AssertionError("the base dominant strategy must require an implementation")
        return {"renderer": type(renderer).__qualname__,
                "strategy": isinstance(base, DominantStrategy),
                "label": renderer.get_comparison_point_label(), "strategy_error": refusal,
                "template_fields": sorted(template)}

    def logging_configuration():
        root = logging.getLogger()
        level, handlers = root.level, root.handlers[:]
        try:
            setup_logging("warning")
            return {"level": root.level, "handlers": [type(handler).__qualname__ for handler in root.handlers]}
        finally:
            root.setLevel(level)
            for handler in root.handlers[:]:
                root.removeHandler(handler)
            for handler in handlers:
                root.addHandler(handler)

    yield model("utility/explicit/records", constructors)
    yield model("utility/explicit/extension-contracts", public_extensions)
    yield model("utility/explicit/logging-configuration", logging_configuration)


def public_helpers(first):
    """Produce cases without changing the environment or accessing the network."""
    for group in (delegates, helpers, timing, renderers, backend, svg_fragments, records):
        yield from group(first)
