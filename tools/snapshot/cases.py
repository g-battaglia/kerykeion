"""Declare deterministic public-API and CLI snapshot calls.

Usage: python tools/snapshot/run.py --out DIR [--select 'svg/*']
"""

import json
import os
from dataclasses import dataclass
from functools import partial
from pathlib import Path
from typing import Callable


@dataclass(frozen=True)
class PythonCase:
    """One public call with explicitly formatted output artifacts."""

    id: str
    call: Callable[[], dict[str, bytes]]
    invalid: bool = False
    error_type: str | None = None


@dataclass(frozen=True)
class CliCase:
    """One argv invocation, optional setup, and expected filesystem effects."""

    id: str
    argv: tuple[str, ...]
    exit_code: int = 0
    setup: tuple[tuple[str, ...], ...] = ()
    files: tuple[str, ...] = ()
    clock_field: str | None = None
    capture_home_path: bool = False
    capture_executable_path: bool = False


def json_bytes(value) -> bytes:
    """Preserve field ordering and exact serialization of Pydantic output."""
    if hasattr(value, "model_dump_json"):
        return value.model_dump_json().encode()
    if isinstance(value, (tuple, list)):
        return b"[" + b",".join(json_bytes(item) for item in value) + b"]"
    if isinstance(value, dict):
        return b"{" + b",".join(json_bytes(key) + b":" + json_bytes(item) for key, item in value.items()) + b"}"
    return json.dumps(value, ensure_ascii=False, allow_nan=False, separators=(",", ":")).encode()


def model(case_id, call, *args, **kwargs):
    """Record both model dumps and the public JSON serialization."""
    def capture():
        result = call(*args, **kwargs)

        def dump(value):
            if hasattr(value, "model_dump"):
                return value.model_dump(mode="json")
            if isinstance(value, (list, tuple)):
                return [dump(item) for item in value]
            if isinstance(value, dict):
                return {key: dump(item) for key, item in value.items()}
            return value

        return {"dump.json": json_bytes(dump(result)), "model.json": json_bytes(result)}

    return PythonCase(case_id, capture)


PLACE = dict(lat=51.5074, lng=0.0, tz_str="Etc/UTC", online=False)
BIRTH = dict(name="Ada", year=1990, month=6, day=15, hour=12, minute=30, **PLACE)
SECOND = dict(BIRTH, name="Grace", year=1992, month=11, day=19, hour=7, lat=-33.8688, lng=151.2093)


def subjects(k):
    """Exercise coordinate, date, house, zodiac and output-option boundaries."""
    from typing import get_args
    from kerykeion.schemas import literals
    from kerykeion.settings.config_constants import ALL_ACTIVE_POINTS, DEFAULT_FIXED_STARS

    birth = k.AstrologicalSubjectFactory.from_birth_data
    profiles = {
        "north": {},
        "south": SECOND,
        "polar": {"lat": 70.0, "lng": 20.0},
        "bce": {"year": -20},
        "sidereal": {"zodiac_type": "Sidereal", "sidereal_mode": "LAHIRI"},
        "user-ayanamsa": {"zodiac_type": "Sidereal", "sidereal_mode": "USER", "custom_ayanamsa_t0": 2451545.0,
                          "custom_ayanamsa_ayan_t0": 23.0},
        "heliocentric": {"perspective_type": "Heliocentric"},
        "topocentric": {"perspective_type": "Topocentric", "altitude": 50.0},
    }
    bundled_base = os.environ.get("KERYKEION_BACKEND") == "libephemeris" and not os.environ.get("KERYKEION_LEB_FILE")
    coverage_error = "kerykeion.schemas.exceptions.KerykeionException"
    for name, changes in profiles.items():
        if bundled_base and name == "bce":
            yield PythonCase(f"subject/{name}", partial(birth, **dict(BIRTH, **changes)), True, coverage_error)
        else:
            yield model(f"subject/{name}", birth, **dict(BIRTH, **changes))
    yield model("subject/iso", k.AstrologicalSubjectFactory.from_iso_utc_time, "Ada", "1990-06-15T12:30:25Z", **PLACE)
    for system in get_args(literals.HousesSystemIdentifier):
        yield model(f"subject/houses-{ord(system)}", birth, **BIRTH, houses_system_identifier=system)
    # The 6.1.1 public reader serves live stellar and galactic anchors on
    # bundled Base at this date. Capture complete models; an error is a failure.
    for mode in get_args(literals.SiderealMode):
        if mode == "USER":
            continue
        name = f"subject/sidereal-{mode.lower()}"
        kwargs = dict(BIRTH, zodiac_type="Sidereal", sidereal_mode=mode)
        yield model(name, birth, **kwargs)
    yield model("subject/wrapped-longitude", birth, **dict(BIRTH, lng=181))
    yield model("subject/all-points", birth, **BIRTH, active_points=ALL_ACTIVE_POINTS, active_fixed_stars=DEFAULT_FIXED_STARS)
    for option in ("dignities", "nakshatra", "gauquelin", "nutation", "local_space", "lunar_phase"):
        yield model(f"subject/calculate-{option}", birth, **BIRTH, **{f"calculate_{option}": option != "lunar_phase"})


def charts(k, first, second):
    """Make fresh chart data so rendering cannot influence another case."""
    c = k.ChartDataFactory

    def composite():
        return c.create_composite_chart_data(k.CompositeSubjectFactory(first(), second()).get_midpoint_composite_subject_model())

    def returned(kind):
        subject = first()
        factory = k.PlanetaryReturnFactory(subject, **PLACE)
        return c.create_return_chart_data(subject, factory.next_return_from_year(2020, kind))

    return {
        "natal": lambda: c.create_natal_chart_data(first()),
        "synastry": lambda: c.create_synastry_chart_data(first(), second()),
        "transit": lambda: c.create_transit_chart_data(first(), second()),
        "composite": composite,
        "solar-return": partial(returned, "Solar"),
        "lunar-return": partial(returned, "Lunar"),
        "dual": lambda: c.create_progression_chart_data(first(), second()),
    }


def drawings(k, chart_factories):
    """Cross chart families with themes and languages, then vary output modes."""
    from itertools import product
    from typing import get_args
    from kerykeion.schemas.literals import KerykeionChartLanguage, KerykeionChartTheme

    def svg(chart, method="generate_svg_string", options=None, **drawer):
        result = getattr(k.ChartDrawer(chart(), **drawer), method)(**(options or {}))
        return {"chart.svg": result.encode()}

    def saved_svg(method):
        from contextlib import chdir
        from tempfile import TemporaryDirectory

        # Each single-threaded worker gets a private directory. Use the same
        # relative path on every run so the printed path needs no redaction.
        with TemporaryDirectory() as root, chdir(root):
            drawer = k.ChartDrawer(chart_factories["natal"]())
            result = getattr(drawer, method)(output_path=".")
            files = sorted(Path.cwd().iterdir())
            if len(files) != 1 or files[0].suffix != ".svg":
                raise ValueError(f"{method} must create one SVG")
            return {"chart.svg": files[0].read_bytes(), "file.json": json_bytes({"name": files[0].name, "result": result})}

    for variant, method in (("full", "save_svg"), ("wheel", "save_wheel_only_svg_file"), ("grid", "save_aspect_grid_only_svg_file")):
        yield PythonCase(f"svg/save/{variant}", partial(saved_svg, method))

    def switch_theme():
        drawer = k.ChartDrawer(chart_factories["natal"](), theme="classic")
        drawer.set_up_theme("dark")
        return {"chart.svg": drawer.generate_svg_string().encode()}

    yield PythonCase("svg/natal/change-theme", switch_theme)
    yield model("report/print", lambda: k.ReportGenerator(chart_factories["natal"]()).print_report(max_aspects=3))

    for name, chart in chart_factories.items():
        yield model(f"chart/{name}", chart)
        yield PythonCase(f"chart/{name}-xml", lambda chart=chart: {"context.xml": k.to_context(chart()).encode()})
        yield PythonCase(f"report/{name}", lambda chart=chart: {"report.txt": k.ReportGenerator(chart()).generate_report().encode()})
        for theme, language, minify in product(get_args(KerykeionChartTheme), get_args(KerykeionChartLanguage), (False, True)):
            if name == "natal":
                if minify and theme != "classic" and language != "EN":
                    continue
            elif theme != "classic" and language != "EN":
                # Natal already covers the full theme/language cross product.
                continue
            suffix = "minified" if minify else "full"
            yield PythonCase(f"svg/{name}/{theme}-{language.lower()}-{suffix}",
                             partial(svg, chart, theme=theme, chart_language=language, options={"minify": minify}))
        if name in {"synastry", "transit", "solar-return", "lunar-return", "dual"}:
            for layout in ("list", "table"):
                yield PythonCase(f"svg/{name}/aspect-layout-{layout}", partial(svg, chart, double_chart_aspect_grid_type=layout))
        for key, method, kwargs in (
            ("wheel", "generate_wheel_only_svg_string", {}),
            ("aspect-grid", "generate_aspect_grid_only_svg_string", {}),
            ("without-css", "generate_svg_string", {"options": {"remove_css_variables": True}}),
            ("external-view", "generate_svg_string", {"external_view": True}),
            ("title", "generate_svg_string", {"custom_title": "Public snapshot"}),
            ("modern", "generate_svg_string", {"style": "modern"}),
            ("house-comparison", "generate_svg_string", {"show_house_position_comparison": True}),
            ("degree-indicators", "generate_svg_string", {"show_degree_indicators": True}),
        ):
            yield PythonCase(f"svg/{name}/{key}", partial(svg, chart, method, **kwargs))


def analysis(k, first, second):
    """Use bounded historic intervals and the same location across search calls."""
    from datetime import datetime
    from kerykeion.dignities import calculate_essential_dignity
    from kerykeion.vedic.nakshatra_utils import calculate_nakshatra

    def series():
        return k.EphemerisDataFactory(datetime(2020, 1, 1), datetime(2020, 1, 4), lat=51.5, lng=0, tz_str="Etc/UTC")

    def returns():
        return k.PlanetaryReturnFactory(first(), **PLACE)

    def series_transits():
        return k.TransitsTimeRangeFactory(first(), series().get_ephemeris_data_as_astrological_subjects())

    def relationship_positions():
        # An older oracle may not export V2; this must not prevent a selected
        # run of unrelated subjects or chart cases.
        from kerykeion.relationship_score.v2 import score_positions

        names = ("Sun", "Moon", "Venus", "Mars", "Ascendant")
        natal, partner = first(), second()
        return score_positions(*(dict((name, getattr(subject, name.lower()).abs_pos) for name in names) for subject in (natal, partner)))

    calls = {
        "aspects/natal": lambda: k.AspectsFactory.natal_aspects(first()),
        "aspects/synastry": lambda: k.AspectsFactory.synastry_aspects(first(), second()),
        "aspects/single": lambda: k.AspectsFactory.single_chart_aspects(first(), axis_orb_limit=3.0),
        "aspects/dual": lambda: k.AspectsFactory.dual_chart_aspects(first(), second(), first_subject_is_fixed=True),
        "aspects/declination": lambda: k.AspectsFactory.single_chart_declination_aspects(first()),
        "aspects/dual-declination": lambda: k.AspectsFactory.dual_chart_declination_aspects(first(), second()),
        "chart/data-factory": lambda: k.ChartDataFactory.create_chart_data("Natal", first()),
        "chart/single-return": lambda: k.ChartDataFactory.create_single_wheel_return_chart_data(returns().next_return_from_year(2020, "Solar")),
        "subject/composite-davison": lambda: k.CompositeSubjectFactory(first(), second()).get_davison_composite_subject_model(),
        "analysis/houses": lambda: k.HouseComparisonFactory(first(), second()).get_house_comparison(),
        "analysis/v2": lambda: k.RelationshipScoreFactoryV2(first(), second()).get_relationship_score(),
        "analysis/v2-positions": relationship_positions,
        "analysis/score-default": lambda: k.RelationshipScoreFactory(first(), second()).get_relationship_score(),
        "analysis/score-v1": lambda: k.RelationshipScoreFactory(first(), second(), score_version="v1").get_relationship_score(),
        "analysis/dominants": lambda: k.DominantsFactory.from_subject(first()),
        "analysis/dominants-birth": lambda: k.DominantsFactory.from_birth_data(**BIRTH, include_score_breakdown=True),
        "analysis/dominant-methods": k.DominantsFactory.available_methods,
        "analysis/receptions": lambda: k.MutualReceptionsFactory.from_subject(first()),
        "analysis/horary": lambda: k.HoraryIndicatorsFactory.from_subject(first()),
        "analysis/midpoints": lambda: k.MidpointFactory.compute(first()),
        "analysis/active-midpoints": lambda: k.MidpointFactory.compute_active_midpoint_points(first(), ["Sun/Moon"]),
        "analysis/dignity": lambda: calculate_essential_dignity("Sun", "Leo", "Fire", 15.0, True),
        "analysis/nakshatra": lambda: calculate_nakshatra(26.0),
        "technique/directions": lambda: k.PrimaryDirectionsFactory.compute(first(), max_years=20),
        # The Ascendant is on the horizon: |meridian distance| equals its
        # diurnal semi-arc, so keep its classification in the exact model dump.
        "technique/speculum": lambda: k.PrimaryDirectionsFactory.compute_speculum(first()),
        "technique/firdaria": lambda: k.FirdariaFactory.from_subject(first(), target_date="2020-01-01"),
        "technique/profections": lambda: k.ProfectionsFactory.from_subject(first(), target_date="2020-01-01"),
        "technique/zodiacal-releasing": lambda: k.ZodiacalReleasingFactory.from_subject(first(), target_date="2020-01-01"),
        "technique/progressions": lambda: k.SecondaryProgressionFactory.compute_full(first(), target_year=2020),
        "technique/progressed-subject": lambda: k.SecondaryProgressionFactory.compute(first(), target_year=2020),
        "technique/solar-arc": lambda: k.SolarArcFactory.compute(first(), target_year=2020),
        "technique/directed-subject": lambda: k.SolarArcFactory.compute_directed_subject(first(), target_year=2020),
        "technique/return-date": lambda: returns().next_return_from_date(2020, 1, return_type="Solar"),
        "technique/return-month": lambda: returns().next_return_from_month_and_year(2020, 2, "Lunar"),
        "technique/return-iso": lambda: returns().next_return_from_iso_formatted_time("2020-01-01T00:00:00Z", "Lunar"),
        "technique/heliocentric-return-jd": lambda: returns().next_heliocentric_return("Mercury", 2458849.5),
        "technique/heliocentric-return-date": lambda: returns().next_heliocentric_return_from_date("Mercury", 2020, 1),
        "technique/heliocentric-return-iso": lambda: returns().next_heliocentric_return_from_iso_formatted_time("Mercury", "2020-01-01T00:00:00Z"),
        "technique/heliocentric-return-year": lambda: returns().next_heliocentric_return_from_year("Mercury", 2020),
        "technique/node-crossing-jd": lambda: returns().next_lunar_node_crossing(2458849.5),
        "technique/node-crossing-date": lambda: returns().next_lunar_node_crossing_from_date(2020, 1),
        "technique/node-crossing-iso": lambda: returns().next_lunar_node_crossing_from_iso_formatted_time("2020-01-01T00:00:00Z"),
        "technique/node-crossing-year": lambda: returns().next_lunar_node_crossing_from_year(2020),
        "series/ephemeris": lambda: series().get_ephemeris_data(),
        "series/ephemeris-models": lambda: series().get_ephemeris_data(as_model=True),
        "series/transits": lambda: series_transits().get_transit_moments(),
        "series/transit-events": lambda: series_transits().get_transit_events(),
        "technique/relocation": lambda: k.RelocatedChartFactory.relocate(first(), 41.9, 12.5, new_tz_str="Europe/Rome"),
        "technique/astrocartography": lambda: k.AstroCartographyFactory.compute(first(), step=10, planets=["Sun", "Moon"]),
        "sky/eclipse-global": lambda: k.EclipseFactory.search_global(start_year=2020, count=2),
        "sky/eclipse-local": lambda: k.EclipseFactory.search_from_location(51.5, 0, start_year=2020, count=1),
        "sky/lunations": lambda: k.LunationFinderFactory.from_iso_range("2020-01-01", "2020-02-01"),
        "sky/lunations-jd": lambda: k.LunationFinderFactory.from_julian_day(2458849.5, 2458880.5),
        "sky/stations": lambda: k.RetrogradeStationFactory.from_iso_range("2020-01-01", "2020-03-01"),
        "sky/stations-jd": lambda: k.RetrogradeStationFactory.from_julian_day(2458849.5, 2458909.5),
        "sky/retrograde-periods": lambda: k.RetrogradeStationFactory.retrograde_periods_from_iso_range("2020-01-01", "2020-03-01"),
        "sky/retrograde-periods-jd": lambda: k.RetrogradeStationFactory.retrograde_periods_from_julian_day(2458849.5, 2458909.5),
        "sky/ingresses": lambda: k.SignIngressFactory.from_iso_range("2020-01-01", "2020-02-01"),
        "sky/ingresses-jd": lambda: k.SignIngressFactory.from_julian_day(2458849.5, 2458880.5),
        "sky/sign-periods": lambda: k.SignIngressFactory.sign_periods_from_iso_range("2020-01-01", "2020-02-01"),
        "sky/sign-periods-jd": lambda: k.SignIngressFactory.sign_periods_from_julian_day(2458849.5, 2458880.5),
        "sky/void-range": lambda: k.VoidOfCourseMoonFactory.from_iso_range("2020-01-01", "2020-01-04"),
        "sky/void-moment": lambda: k.VoidOfCourseMoonFactory.from_datetime(2020, 1, 1, 12, tz_str="Etc/UTC"),
        "sky/moon-phase-details": lambda: k.MoonPhaseDetailsFactory.from_subject(first()),
        "sky/sun-times": lambda: k.SunTimesFactory.from_date(2020, 1, 1, latitude=51.5, longitude=0, tz_str="Etc/UTC"),
        "sky/planetary-hours": lambda: k.PlanetaryHoursFactory.from_datetime(2020, 1, 1, 12, latitude=51.5, longitude=0, tz_str="Etc/UTC"),
        "sky/phenomena": lambda: k.PlanetaryPhenomenaFactory.from_subject(first()),
        "sky/phenomena-jd": lambda: k.PlanetaryPhenomenaFactory.from_julian_day(2458849.5),
        "sky/nodes": lambda: k.PlanetaryNodesFactory.from_subject(first()),
        "sky/nodes-jd": lambda: k.PlanetaryNodesFactory.from_julian_day(2458849.5),
        "sky/mundane-aspects": lambda: k.MundaneAspectFactory.from_iso_range("2020-01-01", "2020-01-05"),
        "sky/mundane-aspects-jd": lambda: k.MundaneAspectFactory.from_julian_day(2458849.5, 2458853.5),
        "sky/fixed-stars": lambda: k.FixedStarDiscoveryFactory.find_prominent_stars(first()),
        "sky/heliacal-rising": lambda: k.HeliacalFactory().next_heliacal_rising(2458849.5, "Venus", lat=51.5, lng=0),
        "sky/occultation-global": lambda: k.OccultationFactory().search_global(2458849.5, 2, count=1),
    }
    for name, call in calls.items():
        yield model(name, call)


def invalid(k):
    """Record public exception classes independently from their messages."""
    birth = k.AstrologicalSubjectFactory.from_birth_data
    for field, values in {
        "month": (0, 13, "blank"), "day": (0, 32, "blank"), "hour": (-1, 24), "minute": (-1, 60),
        "seconds": (-1, 60), "lat": (-91, 91, "north"), "lng": ("west",),
        "tz_str": ("Not/AZone", ""), "zodiac_type": ("other", ""), "perspective_type": ("other", ""),
        "houses_system_identifier": ("?", "XX"), "active_points": (["UnknownPoint"], 7),
    }.items():
        for label, value in enumerate(values):
            yield PythonCase(f"invalid/subject-{field}-{label}", partial(birth, **dict(BIRTH, **{field: value})), invalid=True)
    for value in ("", "not-a-date", "1990-02-30T00:00:00Z", "2020-02-01T90:00:00Z"):
        yield PythonCase(f"invalid/iso-{value.replace(':', '-').lower() or 'empty'}",
                         partial(k.AstrologicalSubjectFactory.from_iso_utc_time, "Ada", value, **PLACE), invalid=True)
    first = partial(birth, **BIRTH)
    for name, call in {
        "solar-arc-target": lambda: k.SolarArcFactory.compute(first(), target_iso_utc_datetime="bad-date"),
        "zr-lot": lambda: k.ZodiacalReleasingFactory.from_subject(first(), lot="unknown", target_date="2020-01-01"),
        "profection-date": lambda: k.ProfectionsFactory.from_subject(first(), target_date="bad-date"),
        "eclipse-latitude": lambda: k.EclipseFactory.search_from_location(91.0, 0.0, start_year=2020),
        "lunation-phase": lambda: k.LunationFinderFactory.from_iso_range("2020-01-01", "2020-01-07", phases=["invalid"]),
        "sun-times-utc-zone": lambda: k.SunTimesFactory.from_date(2020, 1, 1, latitude=51.5, longitude=0, tz_str="Invalid/Zone"),
    }.items():
        yield PythonCase(f"invalid/{name}", call, invalid=True)


def utilities(k, first, second):
    """Call the public helper facades that Core-backed factories can bypass."""
    from datetime import UTC, datetime

    from kerykeion import dignities, utilities as u

    def civil_calendar():
        jd = u.civil_jd(-440, 3, 15, 12.5)
        modern = u.datetime_to_julian(datetime(2000, 1, 1, 12, 0, tzinfo=UTC))
        return {
            "bce": [jd, u.jd_to_iso_date(jd), u.jd_to_iso_datetime(jd)],
            "iso": u.format_astronomical_iso_date(-440, 3, 15),
            "parsed": u.parse_astronomical_iso_moment("-0440-03-15T12:30:00"),
            "leap": [u.civil_leap_year(year) for year in (-400, 0, 1900, 2000)],
            "modern": [modern, u.julian_to_datetime(modern).isoformat()],
        }

    def wall_time():
        zone = u.safe_timezone("America/New_York")
        fold = datetime(2024, 11, 3, 1, 30)
        gap = datetime(2024, 3, 10, 2, 30)
        return {
            "fold": u.is_ambiguous(fold, zone),
            "gap": u.is_nonexistent(gap, zone),
            "fold_sides": [u.localize_naive(fold, zone, is_dst=side).isoformat() for side in (True, False)],
        }

    def angles():
        samples = [-540, -180, -0.5, 0, 180, 359.999, 540]
        return {
            "degree": [u.normalize_degree(value) for value in samples],
            "longitude": [u.normalize_longitude(value) for value in samples],
            "signed": [u.wrap_180(value) for value in samples],
            "mean": u.circular_mean(350, 10),
            "sort": u.circular_sort([350, 10, 45, 70]),
        }

    def formats():
        return {
            "bounded": u.format_degrees_below_bound(29.9999, 30),
            "percent": u.distribute_percentages_to_100({"Fire": 1.0, "Earth": 1.0, "Water": 1.0}),
            "clean": u.strip_illegal_control_chars("A\x00é\tB\nC"),
            "frame": u.normalize_zodiac_type("sidereal"),
        }

    def lunar_phases():
        return {
            "model": u.calculate_moon_phase(2.0, 359.0),
            "angle": [(u.lunar_phase_name_from_degrees(degree), u.lunar_major_phase_from_degrees(degree),
                       u.lunar_stage_from_degrees(degree)) for degree in (0, 89.99, 90, 180, 270, 359.99)],
            "integer": [(u.get_moon_emoji_from_phase_int(phase), u.get_moon_phase_name_from_phase_int(phase))
                        for phase in (1, 8, 15, 22, 28)],
        }

    def traditional_rulers():
        return {
            "sign": [(dignities.get_domicile_ruler(sign), dignities.get_exaltation_ruler(sign))
                     for sign in ("Ari", "Leo", "Aqu")],
            "triplicity": [dignities.get_triplicity_lords("Water", is_diurnal=day) for day in (True, False)],
        }

    def lookup_fixed_star():
        # Older oracles need not expose this helper to run unrelated cases.
        from kerykeion.fixed_stars import star_slug

        subject = k.AstrologicalSubjectFactory.from_birth_data(**BIRTH, active_fixed_stars=["Sirius"])
        return {
            "slug": star_slug(" Alpha-Centauri "),
            "present": subject.find_fixed_star("sirius"),
            "missing": subject.find_fixed_star("No Such Star"),
        }

    def backend_calendar():
        from kerykeion.ephemeris_backend.backend import BACKEND_NAME, ephe
        from surface import signature

        def metadata(method):
            if method is None:
                return None
            return {
                "signature": signature(method),
                "text_signature": getattr(method, "__text_signature__", None),
                "docstring": method.__doc__,
            }

        return {
            "backend": BACKEND_NAME,
            "version": getattr(ephe, "__version__", None),
            "selected_backend": getattr(ephe, "selected_backend", None),
            "instance_julday": metadata(ephe.julday),
            "class_julday": metadata(getattr(type(ephe), "julday", None)),
            "j2000": ephe.julday(2000, 1, 1, 12.0),
        }

    def chart_primitives():
        from datetime import timedelta

        from kerykeion.charts import utils

        scalars = {
            "hms": utils.hms_to_decimal_hours(5, 28, 17),
            "offset": utils.timedelta_to_decimal_hours(timedelta(hours=-3, minutes=-30, seconds=-15)),
            "angle_difference": [utils.degree_difference(a, b) for a, b in ((350, 10), (10, 350), (0, 180))],
            "angle_sum": [utils.degree_sum(a, b) for a, b in ((350, 10.25), (-20, 5), (0, 180))],
            "x": [utils.wheel_x(index, 240, 17.25) for index in (0, 1, 5.5, 11)],
            "y": [utils.wheel_y(index, 240, 17.25) for index in (0, 1, 5.5, 11)],
            "latitude": [utils.convert_latitude_coordinate_to_string(v, "N", "S") for v in (0, -33.8688, 41.9028)],
            "longitude": [utils.convert_longitude_coordinate_to_string(v, "E", "W") for v in (0, -0.1276, 12.4964)],
            "degree_display": [utils.convert_decimal_to_degree_string(29.9999, mode) for mode in ("1", "2", "3")],
            "location": utils.format_location_string("Roma, Lazio, Italia", max_length=12),
            "datetime": utils.format_datetime_with_timezone("2024-07-01T04:30:00+05:30"),
            "moon_parameters": [utils.calculate_moon_phase_chart_params(angle)
                                for angle in (0, 89.99, 90, 180, 270, 359.999)],
        }
        return {
            "scalars.json": json_bytes(scalars),
            "zodiac-slice.svg": utils.draw_zodiac_slice(0, "Natal", 17.25, 1, 240, "stroke: #000", "Tau").encode(),
            "circle.svg": utils.draw_background_circle(240, "#000", "#fff").encode(),
            "lunar-phase.svg": utils.make_lunar_phase(93.5, -33.8688).encode(),
        }

    def chart_rings():
        from kerykeion.charts import utils

        radius, offset, cusp = 240, 36, 17.25
        stroke, fill = "#123456", "#fedcba"
        layers = {
            "degree-ring": utils.draw_degree_ring(radius, offset, cusp, stroke),
            "transit-degree-steps": utils.draw_transit_ring_degree_steps(radius, cusp),
            "transit-ring": utils.draw_transit_ring(radius, fill, stroke),
        }
        for chart in ("Natal", "Transit"):
            single_offset = offset if chart == "Natal" else None
            layers[f"{chart.lower()}-first-circle"] = utils.draw_first_circle(radius, stroke, chart, single_offset)
            layers[f"{chart.lower()}-second-circle"] = utils.draw_second_circle(radius, stroke, fill, chart, single_offset)
            layers[f"{chart.lower()}-third-circle"] = utils.draw_third_circle(radius, stroke, fill, chart, offset)
        return {f"{name}.svg": payload.encode() for name, payload in layers.items()}

    def chart_layout():
        from kerykeion.charts import utils

        names = ("Nordknoten (T)", "月亮", "Spica")
        # Two coincident house boundaries force a zero-width wedge before repair.
        boundaries = [15.0, 15.0, *map(float, range(75, 346, 30))]
        spans = [0.0, 60.0, *([30.0] * 10)]
        # Unequal synthetic cusps exercise the explicit branch without an ephemeris.
        cusps = [(17.25 + 10 * i + (i % 3) * 0.125) % 360 for i in range(36)]
        return {
            "layout.json": json_bytes({
                "escaped_label": utils.escape_svg_text('A & B <C> var(--label) "D"'),
                "label_separation": [utils.label_separation_degrees(11.0, radius) for radius in (192.0, 156.0)],
                "grid_width": [utils.planet_grid_column_width(names, badges) for badges in (False, True)],
                "gauquelin_width": [utils.gauquelin_column_width(badges) for badges in (False, True)],
                "abbreviations": [utils.abbreviate_point_name(name) for name in names],
                "wedges": utils.separate_collapsed_wedges(boundaries, spans, [False] * 12, 1.0),
            }),
            "gauquelin-default.svg": utils.draw_gauquelin_sectors(240, 36, 72, 17.25).encode(),
            "gauquelin-explicit.svg": utils.draw_gauquelin_sectors(240, 36, 72, 17.25, gauquelin_cusps=cusps).encode(),
            "gauquelin-hit-areas.svg": utils.draw_gauquelin_sector_hit_areas(240, 36, 72, 17.25, cusps).encode(),
        }

    def custom_dominant_strategy():
        from kerykeion.schemas.models import DominantsModel

        subject = first()
        calls = []

        class CustomSchool:
            name = "snapshot-school"

            def compute(self, received, config):
                calls.append({
                    "same_subject": received is subject,
                    "active_points": config.active_points,
                    "distribution_method": config.distribution_method,
                    "custom_weights": config.custom_weights,
                    "include_accidental_dignities": config.include_accidental_dignities,
                    "include_score_breakdown": config.include_score_breakdown,
                })
                return DominantsModel(strategy_name=self.name)

        school = CustomSchool()
        result = k.DominantsFactory.from_subject(
            subject, strategy=school, active_points=["Sun", "Moon"],
            distribution_method="pure_count", custom_weights={"Moon": 1.5},
            include_accidental_dignities=True, include_score_breakdown=True,
        )
        return {
            "protocol_match": isinstance(school, k.DominantStrategy),
            "calls": calls,
            "result": result,
        }

    yield PythonCase("utility/chart-primitives", chart_primitives)
    yield PythonCase("utility/chart-rings", chart_rings)
    yield PythonCase("utility/chart-layout", chart_layout)
    for name, call in {
        "custom-dominant-strategy": custom_dominant_strategy,
        "civil-calendar": civil_calendar,
        "backend-calendar": backend_calendar,
        "timezone-fold-gap": wall_time,
        "angles": angles,
        "formatting": formats,
        "lunar-phases": lunar_phases,
        "traditional-rulers": traditional_rulers,
        "fixed-star-lookup": lookup_fixed_star,
        "discepolo-v1-class": lambda: k.RelationshipScoreFactoryV1(first(), second()).get_relationship_score(),
    }.items():
        yield model(f"utility/{name}", call)


def models_and_context(k, first, second):
    """Record public model access and the direct context converter APIs."""
    from kerykeion import context
    from kerykeion.utilities import safe_timezone

    def model_access():
        subject = first()
        polar = k.AstrologicalSubjectFactory.from_birth_data(**dict(BIRTH, lat=70.0))
        return {
            "subject-name": subject.get("name"),
            "sun-degree": subject["sun"].get("abs_pos"),
            "missing-field": subject.get("not_a_field", "fallback"),
            "houses": [
                [chart.houses_system_identifier, chart.effective_houses_system_identifier,
                 chart.effective_houses_system_name]
                for chart in (subject, polar)
            ],
        }

    def context_subject():
        subject = first()
        return {
            "subject.xml": context.astrological_subject_to_context(subject).encode(),
            "point.xml": context.kerykeion_point_to_context(subject.sun).encode(),
            "phase.xml": context.lunar_phase_to_context(subject.lunar_phase).encode(),
        }

    def context_natal():
        chart = k.ChartDataFactory.create_natal_chart_data(first())
        return {
            "chart.xml": context.single_chart_data_to_context(chart).encode(),
            "aspect.xml": context.aspect_to_context(chart.aspects[0]).encode(),
            "elements.xml": context.element_distribution_to_context(chart.element_distribution).encode(),
            "qualities.xml": context.quality_distribution_to_context(chart.quality_distribution).encode(),
        }

    def context_transit():
        transit = second()
        chart = k.ChartDataFactory.create_transit_chart_data(first(), transit)
        comparison = chart.house_comparison
        return {
            "chart.xml": context.dual_chart_data_to_context(chart).encode(),
            "aspect.xml": context.aspect_to_context(chart.aspects[0], is_transit=True).encode(),
            "houses.xml": context.house_comparison_to_context(comparison, is_transit=True).encode(),
            "placement.xml": context.point_in_house_to_context(
                comparison.second_points_in_first_houses[0],
                is_transit=True,
                transit_subject_name=transit.name,
            ).encode(),
        }

    yield model("model-context/access", model_access)
    yield PythonCase("model-context/subject", context_subject)
    yield PythonCase("model-context/natal", context_natal)
    yield PythonCase("model-context/transit", context_transit)
    # Host ZoneInfo can report different causes across platforms. Verify the
    # public exception class independently of the underlying resolver.
    for name, key in (("directory", "Europe"), ("absolute", "/UTC"), ("nul", "a\x00b")):
        yield PythonCase(
            f"model-context/invalid-zone-{name}",
            partial(safe_timezone, key),
            invalid=True,
            error_type="kerykeion.schemas.exceptions.KerykeionException",
        )


def cli_cases():
    """Capture stable help, delivery formats, and native process failures."""
    yield CliCase("cli/help", ("--help",))
    yield CliCase("cli/version", ("--version",))
    for path in (
        "natal", "now", "synastry", "transit", "composite", "return", "progression", "aspects", "dominants", "moon",
        "relationship-score", "ephemeris", "transits", "status", "call",
    ):
        yield CliCase(f"cli/help/{path}", (path, "--help"))
    for group, commands in {
        "subject": ("save", "show", "list", "path", "verify"),
        "technique": ("profections", "firdaria", "zr", "receptions", "horary", "midpoints", "directions", "acg",
                      "heliacal", "relocate", "nodes", "house-comparison", "solar-arc", "fixed-stars"),
        "sky": ("sun-times", "hours", "voc", "eclipses", "lunations", "ingresses", "stations", "mundane", "phenomena", "occultations"),
        "info": ("literals", "points", "stars", "houses", "methods"),
    }.items():
        yield CliCase(f"cli/help/{group}", (group, "--help"))
        for command in commands:
            yield CliCase(f"cli/help/{group}/{command}", (group, command, "--help"))
    place = ("--lng", "0", "--tz", "Etc/UTC", "--name", "Ada", "--offline")
    dt = ("--date", "1990-06-15", "--time", "12:30")
    natal = ("natal", *dt, *place, "--lat", "51.5074")
    for fmt in ("text", "json", "xml", "svg"):
        yield CliCase(f"cli/natal/{fmt}", (*natal, "-f", fmt))
    yield CliCase("cli/natal/file", (*natal, "-f", "svg", "-o", "chart.svg"), files=("chart.svg",))
    yield CliCase("cli/natal/envelope", (*natal, "-f", "json", "--envelope"), clock_field="generated_at")
    yield CliCase("cli/natal/warnings-as-errors", ("--warnings-as-errors", "natal", *dt, *place, "--lat", "70", "-f", "json"), exit_code=9)
    yield CliCase("cli/unknown-option", ("--unknown-option",), exit_code=2)
    save = ("subject", "save", "ada", *natal[1:])
    yield CliCase("cli/profile/save", save, capture_home_path=True)
    yield CliCase("cli/profile/list", ("subject", "list"), setup=(save,))
    yield CliCase("cli/profile/path", ("subject", "path", "ada"), setup=(save,), capture_home_path=True)
    yield CliCase("cli/profile/show", ("subject", "show", "ada", "-f", "json"), setup=(save,), clock_field="created_at")
    yield CliCase("cli/profile/verify", ("subject", "verify", "ada", "-f", "json"), setup=(save,))
    yield CliCase("cli/profile/natal", ("natal", "-s", "ada", "-f", "json"), setup=(save,))
    other = ("subject", "save", "grace", "--date", "1992-11-19", "--time", "07:30", "--lat", "-33.8688",
             "--lng", "151.2093", "--tz", "Etc/UTC", "--name", "Grace", "--offline")
    single, dual = ("-s", "ada"), ("-s", "ada", "-S", "grace")
    window = ("--from", "2020-01-01", "--to", "2020-01-04")
    for name, argv, setup in (
        ("synastry", ("synastry", *dual), (save, other)),
        ("transit", ("transit", *single, "--to-date", "2020-01-03", "--to-time", "12:30"), (save,)),
        ("composite", ("composite", *dual), (save, other)),
        ("return", ("return", *single, "--year", "2020"), (save,)),
        ("progression", ("progression", *single, "--target-year", "2020"), (save,)),
        ("relocate", ("technique", "relocate", *single, "--new-lat", "41.9", "--new-lng", "12.5"), (save,)),
    ):
        for fmt in ("text", "json", "svg"):
            yield CliCase(f"cli/chart/{name}/{fmt}", (*argv, "-f", fmt), setup=setup)
    for name, argv, setup in (
        ("aspects", ("aspects", *dual), (save, other)),
        ("score", ("relationship-score", *dual), (save, other)),
        ("dominants", ("dominants", *single), (save,)),
        ("moon", ("moon", *single), (save,)),
        ("profections", ("technique", "profections", *single, "--target-date", "2020-01-01"), (save,)),
        ("firdaria", ("technique", "firdaria", *single, "--target-date", "2020-01-01"), (save,)),
        ("zr", ("technique", "zr", *single, "--target-date", "2020-01-01", "--levels", "1"), (save,)),
        ("receptions", ("technique", "receptions", *single), (save,)),
        ("horary", ("technique", "horary", *single), (save,)),
        ("midpoints", ("technique", "midpoints", *single, "--planets", "Sun,Moon,Venus"), (save,)),
        ("directions", ("technique", "directions", *single, "--max-years", "20"), (save,)),
        ("acg", ("technique", "acg", *single, "--planets", "Sun,Moon", "--step", "10"), (save,)),
        ("heliacal", ("technique", "heliacal", *single, "--planets", "Venus", "--count", "1"), (save,)),
        ("nodes", ("technique", "nodes", *single), (save,)),
        ("house-comparison", ("technique", "house-comparison", *dual), (save, other)),
        ("solar-arc", ("technique", "solar-arc", *single, "--target-year", "2020"), (save,)),
        ("fixed-stars", ("technique", "fixed-stars", *single), (save,)),
        ("planetary-hours", ("sky", "hours", "--lat", "51.5", "--lng", "0", "--tz", "Etc/UTC",
                             "--from", "2020-01-03T12:30"), ()),
        ("ephemeris", ("ephemeris", *window, "--lat", "51.5", "--lng", "0", "--tz", "Etc/UTC"), ()),
        ("transits", ("transits", *window, *single), (save,)),
        ("eclipses", ("sky", "eclipses", "--start-year", "2020", "--count", "1"), ()),
        ("lunations", ("sky", "lunations", *window), ()),
        ("sun-times", ("sky", "sun-times", "--lat", "51.5", "--lng", "0", "--tz", "Etc/UTC", "--from", "2020-01-03"), ()),
        ("voc", ("sky", "voc", *window), ()),
        ("ingresses", ("sky", "ingresses", *window), ()),
        ("stations", ("sky", "stations", "--from", "2020-01-01", "--to", "2020-03-01"), ()),
        ("mundane", ("sky", "mundane", *window), ()),
        ("phenomena", ("sky", "phenomena", *single, "--planets", "Moon,Venus"), (save,)),
        ("occultations", ("sky", "occultations", *single, "--planet", "Mercury", "--count", "1"), (save,)),
    ):
        for fmt in ("text", "json"):
            yield CliCase(f"cli/result/{name}/{fmt}", (*argv, "-f", fmt), setup=setup)
    for command in ("points", "stars", "houses", "methods"):
        for fmt in ("text", "json"):
            yield CliCase(f"cli/info/{command}/{fmt}", ("info", command, "-f", fmt))
    for fmt in ("text", "json"):
        yield CliCase(f"cli/info/literals/{fmt}", ("info", "literals", "-f", fmt))
    yield CliCase("cli/call/list", ("call", "--list", "-f", "json"))
    yield CliCase("cli/call/explain", ("call", "SunTimesFactory.from_date", "--explain"))
    yield CliCase("cli/status/check", ("status", "--check", "-f", "json"), capture_home_path=True, capture_executable_path=True)
    call = ("call", "SunTimesFactory.from_date", "--param", "year=2024", "--param", "month=6",
            "--param", "day=1", "--param", "latitude=41.9", "--param", "longitude=12.5",
            "--param", "tz_str=Etc/UTC")
    for fmt in ("text", "json"):
        yield CliCase(f"cli/additional/call/{fmt}", (*call, "-f", fmt))
        yield CliCase(f"cli/additional/status/{fmt}", ("status", "-f", fmt),
                      capture_home_path=True, capture_executable_path=True)
    yield CliCase("cli/additional/profile-verify/text", ("subject", "verify", "ada", "-f", "text"), setup=(save,))
    yield CliCase("cli/additional/call-list/text", ("call", "--list", "-f", "text"))
    yield CliCase("cli/additional/status-check/text", ("status", "--check", "-f", "text"),
                  capture_home_path=True, capture_executable_path=True)
    yield PythonCase("cli/man-page", lambda: {"kerykeion.1": (Path(__file__).resolve().parents[2] / "cli/man/man1/kerykeion.1").read_bytes()})


def cli_command_contracts():
    """Capture family-specific exits, warnings, envelopes and output files."""
    save = (
        'subject', 'save', 'ada', '--date', '1990-06-15', '--time', '12:30',
        '--lat', '51.5074', '--lng', '0', '--tz', 'Etc/UTC', '--name', 'Ada', '--offline',
    )
    polar = (
        'subject', 'save', 'polar', '--date', '1990-06-15', '--time', '12:30',
        '--lat', '70', '--lng', '0', '--tz', 'Etc/UTC', '--name', 'Polar', '--offline',
    )
    window = ('--from', '2020-01-01', '--to', '2020-01-04')
    call = (
        'call', 'SunTimesFactory.from_date', '--param', 'year=2024', '--param', 'month=6',
        '--param', 'day=1', '--param', 'latitude=41.9', '--param', 'longitude=12.5',
        '--param', 'tz_str=Etc/UTC',
    )
    for family, argv, setup in (
        ('technique', ('technique', 'firdaria', '-s', 'ada', '--target-date', '2020-01-01'), (save,)),
        ('sky', ('sky', 'hours', '--lat', '51.5', '--lng', '0', '--tz', 'Etc/UTC',
                 '--from', '2020-01-03T12:30'), ()),
        ('analysis', ('aspects', '-s', 'ada'), (save,)),
        ('series', ('transits', *window, '-s', 'ada'), (save,)),
        ('charts', ('return', '-s', 'ada', '--year', '2020'), (save,)),
        ('subject', ('subject', 'verify', 'ada'), (save,)),
        ('info', ('info', 'stars'), ()),
        ('call', call, ()),
    ):
        prefix = f'cli/typed/{family}'
        yield CliCase(f'{prefix}/envelope', (*argv, '-f', 'json', '--envelope'),
                      setup=setup, clock_field='generated_at')
        yield CliCase(f'{prefix}/file', (*argv, '-f', 'json', '-o', 'result.json'),
                      setup=setup, files=('result.json',))
    for name, argv, setup, code in (
        ('technique/invalid-level', ('technique', 'zr', '-s', 'ada', '--levels', '5'), (save,), 4),
        ('technique/invalid-latitude-band', ('technique', 'acg', '-s', 'ada', '--lat-range', '1,2,bad'), (save,), 4),
        ('technique/polar-warning', ('technique', 'firdaria', '-s', 'polar', '--target-date', '2020-01-01',
                                    '-f', 'json'), (polar,), 0),
        ('sky/missing-range-bound', ('sky', 'lunations', '--from', '2020-01-01'), (), 4),
        ('sky/incomplete-location', ('sky', 'hours', '--from', '2020-01-03T12:30', '--lat', '41.9',
                                     '--tz', 'Etc/UTC'), (), 4),
        ('analysis/missing-profile', ('aspects', '-s', 'absent', '-f', 'json'), (save,), 4),
        ('analysis/polar-warning', ('aspects', '-s', 'polar', '-f', 'json'), (polar,), 0),
        ('series/reversed-range', ('transits', '--from', '2020-01-04', '--to', '2020-01-01', '-s', 'ada'), (save,), 4),
        ('charts/missing-return-year', ('return', '-s', 'ada', '-f', 'json'), (save,), 4),
        ('charts/partial-transit-date', ('transit', '-s', 'ada', '--to-date', '2020-01-03', '-f', 'json'), (save,), 4),
        ('subject/missing-profile', ('subject', 'verify', 'abo', '-f', 'json'), (save,), 4),
        ('info/unsupported-format', ('info', 'stars', '-f', 'svg'), (), 5),
        ('call/unknown-target', ('call', 'SunTimesFactory.unavailable', '-f', 'json'), (), 4),
        ('call/wrong-parameter', (*call, '--param', 'unused=1', '-f', 'json'), (), 4),
    ):
        yield CliCase(f'cli/typed/{name}', argv, exit_code=code, setup=setup)


def api_surface(k, first, second):
    """Record module exports and representative stateful instances separately."""
    from surface import instance_surface, module_surface, modules

    for name in modules():
        yield PythonCase(f"api/modules/{name}", partial(module_surface, name))
    factories = {
        "drawer": lambda: k.ChartDrawer(k.ChartDataFactory.create_natal_chart_data(first())),
        "report": lambda: k.ReportGenerator(first()),
        "planetary-return": lambda: k.PlanetaryReturnFactory(first(), **PLACE),
        "composite": lambda: k.CompositeSubjectFactory(first(), second()),
        "relationship-score": lambda: k.RelationshipScoreFactory(first(), second()),
        "relationship-score-v2": lambda: k.RelationshipScoreFactoryV2(first(), second()),
        "house-comparison": lambda: k.HouseComparisonFactory(first(), second()),
    }
    for name, factory in factories.items():
        yield PythonCase(f"api/instances/{name}", partial(instance_surface, factory))


def all_cases():
    """Enumerate cases in reproducible order without evaluating astronomy."""
    import kerykeion as k
    from public_helpers import public_helpers

    first = partial(k.AstrologicalSubjectFactory.from_birth_data, **BIRTH)
    second = partial(k.AstrologicalSubjectFactory.from_birth_data, **SECOND)
    yield from subjects(k)
    yield from drawings(k, charts(k, first, second))
    yield from analysis(k, first, second)
    yield from utilities(k, first, second)
    yield from public_helpers(first)
    yield from models_and_context(k, first, second)
    yield from invalid(k)
    yield from cli_cases()
    yield from cli_command_contracts()
    yield from api_surface(k, first, second)
