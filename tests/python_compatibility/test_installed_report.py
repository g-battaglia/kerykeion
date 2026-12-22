"""S1 report outputs over canonical manual subjects and technique results."""

import contextlib
import io
import json
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from installed_charts_support import chart, differential, observe, subject


def snapshot():
    from kerykeion.report import ReportGenerator
    from kerykeion.schemas import models as m
    year = m.ProfectionYearModel(age=3, house=4, sign="Can", lord="Moon", year_start="START", year_end="END")
    sub = m.FirdariaSubPeriodModel(lord="Moon", start="START", end="END")
    period = m.FirdariaPeriodModel(lord="Sun", years=10, age_start=0, age_end=10,
                                  start="START", end="END", sub_periods=[sub])
    zr = m.ZRPeriodModel(sign="Ari", level=1, start="START", end="END", years=25)
    reception = m.MutualReceptionModel(first_planet="Sun", second_planet="Moon", reception_type="domicile")
    inputs = {
        "subject": subject(), "natal": chart(), "synastry": chart(True),
        "moon": m.MoonPhaseOverviewModel.model_construct(timestamp=0, datestamp="Manual", moon=m.MoonPhaseMoonSummaryModel()),
        "profections": m.ProfectionsModel(current=year, years=[year]),
        "firdaria": m.FirdariaModel(is_diurnal=True, periods=[period], current=period, current_sub=sub),
        "horary": m.HoraryIndicatorsModel(querent=m.HorarySignificatorModel(house=1), quesited=m.HorarySignificatorModel(house=7)),
        "receptions": m.MutualReceptionsModel(receptions=[reception]),
        "dominants": m.DominantsModel(strategy_name="manual", planets=[m.DominantScoreModel(name="Sun", score=1, percentage=100, rank=1, is_dominant=True)]),
        "zodiacal": m.ZodiacalReleasingModel(lot="fortune", lot_sign="Ari", lot_degree=0, periods=[zr], current_path=[zr]),
    }
    result = {name: observe(lambda value=value: ReportGenerator(value).generate_report()) for name, value in inputs.items()}
    for count in (0, 1, -1):
        result[f"aspect_limit_{count}"] = observe(lambda count=count: ReportGenerator(chart(), max_aspects=count).generate_report())
    result["without_aspects"] = observe(lambda: ReportGenerator(chart(), include_aspects=False).generate_report())
    result["unsupported"] = observe(lambda: ReportGenerator(42))
    output = io.StringIO()
    with contextlib.redirect_stdout(output):
        returned = ReportGenerator(inputs["profections"]).print_report()
    result["printed"] = [returned, output.getvalue()]
    result.update(additional_snapshots(inputs))
    return result


def additional_snapshots(inputs):
    """Canonical stored inputs retain all consumed public sections and settings."""
    import datetime as dt
    from unittest.mock import patch
    from kerykeion.report import ReportGenerator
    from kerykeion.report import generator as report
    from kerykeion.schemas import models as m
    from kerykeion.utilities.core import get_available_astrological_points_list, get_houses_list
    from installed_charts_support import chart_kind

    result = {}
    for kind in ("Natal", "Composite", "Synastry", "Transit", "Progression",
                 "SingleReturnChart", "DualReturnChart"):
        result["chart_kind_" + kind] = observe(
            lambda kind=kind: ReportGenerator(chart_kind(kind)).generate_report())
    labelled = ReportGenerator(chart())
    for label in (None, "Custom", "Natal"):
        labelled.chart_type = label
        result[f"public_chart_label_{label}"] = observe(labelled.generate_report)
    for year in (-1, 0, 1, 2000):
        value = subject("Name\x1b中é")
        value.year = year
        value.city = "City\x00"
        value.nation = "Nation\x7f"
        value.coincident_house_cusps = [[1, 2], [3, 4, 5]]
        result[f"subject_year_{year}"] = observe(lambda value=value: ReportGenerator(value).generate_report())

    value = subject()
    value.sun.essential_dignity = "Domicile"
    value.sun.nakshatra, value.sun.nakshatra_number = "Rohini", 4
    value.sun.nakshatra_pada, value.sun.nakshatra_lord = 2, "Moon"
    value.sun.gauquelin_sector = 2.675
    value.sun.motion_state, value.sun.is_out_of_bounds = "stationary_retrograde", True
    value.sun.declination, value.sun.magnitude, value.sun.retrograde = -3.125, 2.675, True
    value.sun.position = 29.999
    value.active_points = ["Moon", "Sun", "Ascendant", "Moon", "Pars_Fortunae"]
    value.pars_fortunae = value.sun.model_copy(update={"name": "Pars_Fortunae"})
    value.fixed_stars = [value.sun.model_copy(update={"name": "Regulus"}),
                         value.moon.model_copy(update={"name": "unknown_manual_star", "magnitude": None})]
    value.active_midpoints = [value.sun.model_copy(update={"name": "Sun_Moon", "point_type": "Midpoint"})]
    value.lunar_phase = m.LunarPhaseModel.model_construct(
        moon_phase_name="Full Moon", moon_emoji="🌕", degrees_between_s_m=180.0,
        moon_phase=14, sun_phase=14, major_phase="Full Moon", stage="waxing")
    value.polar_house_fallbacks = [
        m.PolarHouseFallbackModel(strategy="clamp_latitude", requested_house_system_identifier="G",
            requested_house_system_name="Gauquelin", used_house_system_identifier="G",
            used_house_system_name="Gauquelin", latitude=70.0, used_latitude=65.0, message="manual"),
        m.PolarHouseFallbackModel(strategy="substitute_system", requested_house_system_identifier="P",
            requested_house_system_name="Placidus", used_house_system_identifier="O",
            used_house_system_name="Porphyry", latitude=70.0, used_latitude=70.0, message="manual"),
    ]
    result["enriched_subject"] = observe(lambda: ReportGenerator(value).generate_report())
    result["effective_houses"] = [value.effective_houses_system_identifier, value.effective_houses_system_name]
    for used in (None, "", "Porphyry"):
        value.polar_house_fallbacks[-1].used_house_system_name = used
        result[f"effective_houses_name_{used}"] = value.effective_houses_system_name
    for function, names in ((get_houses_list, "houses_names_list"),
                            (get_available_astrological_points_list, "active_points")):
        selected = function(value)
        result["collection_" + names] = [item.name for item in selected]
        result["original_objects_" + names] = all(
            item is getattr(value, name.lower()) for item, name in zip(selected, getattr(value, names)))
    empty = value.model_copy(update={"houses_names_list": [], "active_points": [], "fixed_stars": [],
                                     "active_midpoints": [], "lunar_phase": None})
    result["empty_subject_channels"] = observe(lambda: ReportGenerator(empty).generate_report())

    event = m.MoonPhaseEventMomentModel(datestamp="0000-01-01")
    rich_moon = m.MoonPhaseOverviewModel(
        timestamp=0, datestamp="Manual 中",
        moon=m.MoonPhaseMoonSummaryModel(
            phase_name="Full Moon", emoji="🌕", major_phase="Full Moon", stage="waxing",
            illumination="33%", age_days=2, age_days_precise=2.675, lunar_cycle="synthetic",
            zodiac=m.MoonPhaseZodiacModel(sun_sign="Ari", moon_sign="Can"),
            detailed=m.MoonPhaseMoonDetailedModel(
                illumination_details=m.MoonPhaseIlluminationDetailsModel(
                    percentage=33.25, visible_fraction=0.3325, phase_angle=2.675),
                upcoming_phases=m.MoonPhaseUpcomingPhasesModel(
                    new_moon=m.MoonPhaseMajorPhaseWindowModel(last=event, next=event),
                    full_moon=m.MoonPhaseMajorPhaseWindowModel(last=None, next=event))),
            next_lunar_eclipse=m.MoonPhaseEclipseModel(datestamp="0000-02-03", type="manual")),
        sun=m.MoonPhaseSunInfoModel(
            sunrise=dt.datetime(2000, 1, 1, 4, 5, tzinfo=dt.timezone.utc),
            sunset=dt.datetime(2000, 1, 1, 18, 9, tzinfo=dt.timezone(dt.timedelta(hours=2))),
            solar_noon=dt.datetime(2000, 1, 1, 12, 3, tzinfo=dt.timezone.utc),
            day_length=dt.timedelta(seconds=149),
            position=m.MoonPhaseSunPositionModel(altitude=2.675, azimuth=123.25),
            next_solar_eclipse=m.MoonPhaseSolarEclipseModel(datestamp="0000-03-04", type="manual")),
        location=m.MoonPhaseLocationModel(latitude="1.25", longitude="-2.5", using_default_location=False))
    result["moon_all_sections"] = observe(lambda: ReportGenerator(rich_moon).generate_report())
    for seconds in (-91, -90, -31, -30, -29.5, 29.5, 30, 149):
        rich_moon.sun.day_length = dt.timedelta(seconds=seconds)
        result[f"moon_duration_{seconds}"] = observe(lambda: ReportGenerator(rich_moon).generate_report())

    score = m.DominantScoreModel(name="synthetic_中_é", score=2.675, percentage=33.25, rank=1, is_dominant=True)
    dominant = m.DominantsModel(strategy_name="synthetic_method", dominant_planet="North_Node",
                               planets=[score], signs=[score], elements=[score], qualities=[score],
                               houses=[score], polarities=[score], hemispheres=[score], quadrants=[score])
    generator = ReportGenerator(dominant)
    result["all_dominant_categories"] = observe(generator.generate_report)
    dominant.strategy_name = "changed_strategy"
    dominant.planets[0].score = -3.125
    result["public_between_call_mutation"] = observe(generator.generate_report)
    for value in ("é", "中🌕", "a\nb", "a\rb", "a\u2028b", "\x1b[31mcolor\x1b[0m", ""):
        dominant.strategy_name = value
        result["unicode_" + repr(value)] = observe(generator.generate_report)
    malformed = m.MutualReceptionsModel.model_construct(receptions=[
        m.MutualReceptionModel.model_construct(first_planet="first\rsecond", second_planet="Moon",
                                               reception_type="domicile")])
    result["malformed_multiline_error"] = observe(lambda: ReportGenerator(malformed).generate_report())
    with patch.object(m.DominantsModel, "model_dump", side_effect=AssertionError("model_dump forbidden")):
        result["no_python_serializer"] = observe(lambda: ReportGenerator(dominant).generate_report())
    options = {"dominants": dominant,
               "profections": inputs["profections"].model_copy(update={"years": []}),
               "firdaria": inputs["firdaria"].model_copy(update={"periods": [], "current": None, "current_sub": None}),
               "horary": inputs["horary"].model_copy(update={"ascendant_degree": None, "considerations": [], "mutual_receptions": []}),
               "receptions": m.MutualReceptionsModel(receptions=[]),
               "zodiacal": inputs["zodiacal"].model_copy(update={"periods": [], "current_path": []})}
    for name, model in options.items():
        result["empty_" + name] = observe(lambda model=model: ReportGenerator(model).generate_report())
    score_chart = chart(True)
    score_chart.relationship_score = m.RelationshipScoreModel(
        score_value=4, score_description="Important", is_destiny_sign=True,
        aspects=[m.RelationshipScoreAspectModel(p1_name="Sun", p2_name="Moon", aspect="conjunction", orbit=1.25)],
        subjects=[])
    result["relationship_score_supporting_rows"] = observe(lambda: ReportGenerator(score_chart).generate_report())
    with patch.dict(report.ASPECT_SYMBOLS, conjunction="CUSTOM"), \
            patch.dict(report.MOVEMENT_SYMBOLS, Static="S"), \
            patch.dict(report.HORARY_CONSIDERATION_LABELS, moon_void="CUSTOM CONSIDERATION"):
        data = chart()
        data.aspects = [m.AspectModel.model_construct(p1_name="Sun", p2_name="Moon", p1_owner="First", p2_owner="Second", aspect="conjunction",
            orbit=1.25, aspect_degrees=0, diff=1.25, p1_abs_pos=280.0, p2_abs_pos=10.0,
            p1=0, p2=1, aspect_movement="Static")]
        result["mutable_symbols"] = observe(lambda: ReportGenerator(data).generate_report())
        horary = inputs["horary"].model_copy(update={"considerations": [
            m.HoraryConsiderationModel(key="moon_void", status="caution")]})
        result["mutable_horary_labels"] = observe(lambda: ReportGenerator(horary).generate_report())
    return result


class S1ReportTests(unittest.TestCase):
    def test_public_reports_match_source(self):
        differential(self, Path(__file__))


if __name__ == "__main__":
    if "--snapshot" in sys.argv:
        sys.path.insert(0, sys.argv[-1])
        print(json.dumps(snapshot(), ensure_ascii=True))
    else:
        unittest.main()
