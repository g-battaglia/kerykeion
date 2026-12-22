"""S1 public XML context outputs for supplied canonical models."""

import datetime
import json
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from installed_charts_support import chart, observe, subject
from installed_differential import differential


def snapshot():
    from kerykeion import context as c
    from kerykeion.schemas import models as m
    from kerykeion.secondary_progressions import SolarArcSubjectModel
    from kerykeion.midpoints import MidpointModel, MidpointAspectModel
    from kerykeion.secondary_progressions import SolarArcDirectedPointModel, SolarArcDirectedAspectModel
    first = subject()
    aspect = m.AspectModel(p1_name="Sun", p1_owner=first.name, p1_abs_pos=280.0,
        p2_name="Moon", p2_owner="Second", p2_abs_pos=10.0, aspect="square",
        orbit=0.0, aspect_degrees=90, diff=90.0, p1=0, p2=1,
        aspect_movement="Separating")
    placement = m.PointInHouseModel(point_name="Sun", point_degree=10.0, point_sign="Cap",
        point_owner_name=first.name, projected_house_number=7,
        projected_house_name="Seventh_House", projected_house_owner_name="Second")
    comparison = m.HouseComparisonModel(first_subject_name=first.name, second_subject_name="Second",
        first_points_in_second_houses=[placement], second_points_in_first_houses=[])
    transit = m.TransitMomentModel(date="2000-01-01T12:00:00Z", aspects=[aspect], subject=first)
    transits = m.TransitsTimeRangeModel(transits=[transit], subject=first, dates=[transit.date])
    arc = SolarArcSubjectModel(natal_name=first.name, target_iso_utc_datetime=transit.date, solar_arc=30.0)
    midpoint = MidpointModel(point_a="Sun", point_b="Moon", point_a_abs_pos=280.0,
        point_b_abs_pos=10.0, midpoint_abs_pos=325.0, midpoint_sign="Aqu",
        midpoint_position=25.0, midpoint_modulus_90=55.0)
    lunar = m.LunarPhaseModel.model_construct(degrees_between_s_m=90.0, moon_phase=7, sun_phase=7,
        moon_emoji="🌒", moon_phase_name="First Quarter", sun_phase_name="First Quarter")
    moon = m.MoonPhaseOverviewModel.model_construct(timestamp=0, datestamp="Manual",
        moon=m.MoonPhaseMoonSummaryModel(age_days=2),
        sun=m.MoonPhaseSunInfoModel(sunrise=datetime.datetime(2000, 1, 1, 6, tzinfo=datetime.timezone.utc),
                                  day_length=datetime.timedelta(hours=12)))
    result = {
        "aspect": observe(lambda: c.aspect_to_context(aspect)),
        "synastry_aspect": observe(lambda: c.aspect_to_context(aspect, is_synastry=True)),
        "transit_aspect": observe(lambda: c.aspect_to_context(aspect, is_transit=True)),
        "placement": observe(lambda: c.point_in_house_to_context(placement)),
        "house_comparison": observe(lambda: c.house_comparison_to_context(comparison)),
        "transit": observe(lambda: c.transit_moment_to_context(transit)),
        "transit_range": observe(lambda: c.transits_time_range_to_context(transits)),
        "solar_arc": observe(lambda: c.solar_arc_to_context(arc)),
        "midpoints": observe(lambda: c.midpoints_to_context([midpoint])),
        "midpoint_dispatch": observe(lambda: c.to_context([midpoint])),
        "point": observe(lambda: c.kerykeion_point_to_context(first.sun)),
        "lunar": observe(lambda: c.lunar_phase_to_context(lunar)),
        "subject": observe(lambda: c.astrological_subject_to_context(first)),
        "single": observe(lambda: c.single_chart_data_to_context(chart())),
        "dual": observe(lambda: c.dual_chart_data_to_context(chart(True))),
        "elements": observe(lambda: c.element_distribution_to_context(chart().element_distribution)),
        "qualities": observe(lambda: c.quality_distribution_to_context(chart().quality_distribution)),
        "moon": observe(lambda: c.moon_phase_overview_to_context(moon)),
        "dispatch": observe(lambda: c.to_context(first)),
        "empty": observe(lambda: c.to_context([])),
        "unsupported": observe(lambda: c.to_context(object())),
    }
    rich_arc = arc.model_copy(update={
        "directed_points": [SolarArcDirectedPointModel(name="Sun", natal_abs_pos=280.0,
            directed_abs_pos=310.0, natal_sign="Cap", directed_sign="Aqu",
            directed_position=10.0, sign_changed=True)],
        "directed_to_natal_aspects": [SolarArcDirectedAspectModel(directed_point="Sun",
            natal_point="Moon", directed_abs_pos=310.0, natal_abs_pos=10.0,
            aspect="square", aspect_degrees=90, orb=0.5)],
    })
    rich_midpoint = midpoint.model_copy(update={"aspects_to_midpoint": [
        MidpointAspectModel(point_name="Venus", point_abs_pos=300.0,
            aspect="conjunction", aspect_degrees=0, orb=2.5)]})
    result["solar_arc_nested_models"] = observe(lambda: c.solar_arc_to_context(rich_arc))
    result["midpoint_nested_model"] = observe(lambda: c.midpoints_to_context([rich_midpoint]))
    absent = first.sun.model_copy(update={"house": None, "retrograde": None, "speed": None, "declination": None})
    result["optional_point"] = observe(lambda: c.kerykeion_point_to_context(absent))
    # Canonical model changes between calls remain observable. Each call
    # converts current declared fields before the shared typed XML renderer.
    first.name = "Updated <&> \"'\x00\x01\x7f\n"
    first.sun.position = 12.5
    result["mutated_subject"] = observe(lambda: c.astrological_subject_to_context(first))
    result["mutated_point"] = observe(lambda: c.to_context(first.sun))
    result["subject_transit_role"] = observe(lambda: c.astrological_subject_to_context(first, True))
    from installed_charts_support import chart_kind
    for kind in ("Composite", "SingleReturnChart", "DualReturnChart"):
        data = chart_kind(kind)
        result["canonical_chart_" + kind] = observe(lambda data=data: c.to_context(data))
    bounded = first.sun.model_copy(update={"position": 29.999, "abs_pos": 359.999,
        "speed": -1.23455, "declination": -12.125, "retrograde": True})
    result["point_degree_bounds"] = observe(lambda: c.kerykeion_point_to_context(bounded))
    offset = datetime.timezone(datetime.timedelta(hours=-1, seconds=-23, microseconds=-456789))
    sun = m.MoonPhaseSunInfoModel(
        sunrise=datetime.datetime(2000, 1, 1, 6, 7, 8, 123456, tzinfo=offset),
        solar_noon=datetime.datetime(2000, 1, 1, 12, tzinfo=datetime.timezone.utc),
        day_length=datetime.timedelta(days=-1, seconds=3600, microseconds=123456))
    temporal = moon.model_copy(update={"sun": sun})
    result["moon_temporal_components"] = observe(lambda: c.moon_phase_overview_to_context(temporal))
    rich_moon = m.MoonPhaseOverviewModel(
        timestamp=-1, datestamp="Supplied <&> lunar overview",
        moon=m.MoonPhaseMoonSummaryModel(
            phase=0.1255, phase_name="First Quarter", major_phase="New Moon",
            stage="waxing", illumination="12%", age_days=4, emoji="🌒",
            zodiac=m.MoonPhaseZodiacModel(sun_sign="Ari", moon_sign="Cap"),
            moonrise="rise<&>", moonrise_timestamp=-2, moonset="set", moonset_timestamp=3,
            next_lunar_eclipse=m.MoonPhaseEclipseModel(
                timestamp=4, datestamp="eclipse", type="Partial", visibility_regions="A&B"),
            detailed=m.MoonPhaseMoonDetailedModel(
                position=m.MoonPhaseMoonPositionModel(altitude=2.675, azimuth=-12.125,
                    distance=123.5, parallactic_angle=1.25, phase_angle=90.0),
                visibility=m.MoonPhaseVisibilityModel(visible_hours=3.25,
                    best_viewing_time="midnight", visibility_rating="good", illumination="12%",
                    viewing_conditions=m.MoonPhaseViewingConditionsModel(phase_quality="clear",
                        recommended_equipment=m.MoonPhaseViewingEquipmentModel(
                            filters="green", telescope="small", best_magnification="40x"))),
                upcoming_phases=m.MoonPhaseUpcomingPhasesModel(
                    new_moon=m.MoonPhaseMajorPhaseWindowModel(
                        last=m.MoonPhaseEventMomentModel(timestamp=-5, days_ago=2, name="last"),
                        next=m.MoonPhaseEventMomentModel(timestamp=8, days_ahead=5,
                            description="next & bright")),
                    full_moon=m.MoonPhaseMajorPhaseWindowModel()),
                illumination_details=m.MoonPhaseIlluminationDetailsModel(
                    percentage=12.25, visible_fraction=0.12505, phase_angle=45.125)),
            events=m.MoonPhaseEventsModel(moonrise_visible=False, moonset_visible=True,
                optimal_viewing_period=m.MoonPhaseOptimalViewingPeriodModel(
                    start_time="20:00", end_time="22:00", duration_hours=2.25,
                    viewing_quality="clear", recommendations=["look <west>", "take & share"]))),
        sun=sun.model_copy(update={"position": m.MoonPhaseSunPositionModel(
            altitude=1.25, azimuth=2.675, distance=3.5),
            "next_solar_eclipse": m.MoonPhaseSolarEclipseModel(timestamp=10,
                datestamp="solar", type="Annular", visibility_regions="A&B")}),
        location=m.MoonPhaseLocationModel(latitude="12.0", longitude="-3.5", precision=6,
            using_default_location=False, note="supplied <&>"))
    result["moon_all_optional_sections"] = observe(lambda: c.to_context(rich_moon))
    rich_moon.moon.events.optimal_viewing_period.recommendations = []
    rich_moon.moon.detailed.visibility.viewing_conditions.recommended_equipment = None
    result["moon_empty_optional_sections"] = observe(lambda: c.moon_phase_overview_to_context(rich_moon))

    # These imported names are public aliases, even though context internals
    # now call the Rust XML owner directly.
    from kerykeion.context import serializer
    result["public_xml_aliases"] = {
        "escape": serializer.escape("<&>"),
        "quoteattr": serializer.quoteattr("both \"'\n"),
    }
    # Exercise native text and attribute composition through canonical public
    # models. These strings are application data, not private XML helper hooks.
    for index, text in enumerate((
        "", "&<> &amp;", 'double " quote', "single ' quote",
        'both " and \'', "line\nreturn\rtab\t", "controls\x00\x01\x0b\x1f\x7f",
        "Unicode λ 日本語 🌒 <&>",
    )):
        xml_input = m.MoonPhaseOverviewModel(
            timestamp=0, datestamp=text,
            moon=m.MoonPhaseMoonSummaryModel(illumination=text),
            location=m.MoonPhaseLocationModel(note=text))
        result["public_xml_text_and_attributes_" + str(index)] = observe(
            lambda xml_input=xml_input: c.moon_phase_overview_to_context(xml_input))
    # XML consumes percentage metadata, not totals or other chart analyses.
    # Reduced canonical models therefore need only their actual XML fields.
    reduced = chart()
    reduced.element_distribution = m.ElementDistributionModel.model_construct(
        fire_percentage=7, earth_percentage=13, air_percentage=29, water_percentage=51)
    reduced.quality_distribution = m.QualityDistributionModel.model_construct(
        cardinal_percentage=17, fixed_percentage=31, mutable_percentage=52)
    result["chart_consumed_distribution_fields"] = observe(lambda: c.to_context(reduced))
    reduced_dual = chart(True)
    reduced_dual.relationship_score = m.RelationshipScoreModel.model_construct(
        score_value=71, score_description="Rare Exceptional", is_destiny_sign=True)
    result["chart_consumed_score_fields"] = observe(lambda: c.to_context(reduced_dual))

    # The same object is converted anew after between-call public mutations.
    # Neither rendering nor projection changes any model_fields_set.
    def live_chart():
        data = chart()
        fields = (set(data.model_fields_set), set(data.subject.model_fields_set),
                  set(data.subject.sun.model_fields_set))
        before = c.to_context(data)
        unchanged = fields == (set(data.model_fields_set), set(data.subject.model_fields_set),
                               set(data.subject.sun.model_fields_set))
        data.subject.name = "Changed <&> chart"
        data.subject.sun = data.subject.sun.model_copy(update={"position": 12.5, "abs_pos": 282.5})
        data.subject.first_house.position = 2.75
        data.active_points = ["Moon", "Sun"]
        data.element_distribution.fire_percentage = 83
        fields = (set(data.model_fields_set), set(data.subject.model_fields_set),
                  set(data.subject.sun.model_fields_set))
        after = c.to_context(data)
        return [before, after, unchanged,
                fields == (set(data.model_fields_set), set(data.subject.model_fields_set),
                           set(data.subject.sun.model_fields_set))]
    result["chart_live_fields_and_fieldsets"] = observe(live_chart)
    return result


class S1ContextTests(unittest.TestCase):
    def test_public_context_match_source(self):
        differential(self, Path(__file__))


if __name__ == "__main__":
    if "--snapshot" in sys.argv:
        sys.path.insert(0, sys.argv[-1])
        print(json.dumps(snapshot(), ensure_ascii=True))
    else:
        unittest.main()
