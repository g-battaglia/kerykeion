"""Installed public context-serializer checks, not full Python 1:1 acceptance.

Exercises the public ``kerykeion.context`` ingress through the installed
wheel: export surface (16 names), top-level ``to_context`` re-export,
point/lunar-phase/aspect/distribution converters, None omission, dispatcher
routing including the empty-list TypeError, and a live offline subject
end-to-end. No Python astronomy engine is imported; the serializer is pure
model-to-XML formatting, which is not default LibEphemeris parity.
Remaining families (primary directions and the other mapped families)
stay open.
"""

import importlib.abc
import sys
import unittest


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """A Python engine import is an error, not a permitted hidden fallback."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
import kerykeion  # noqa: E402
import kerykeion.context  # noqa: E402
from kerykeion.context import (  # noqa: E402
    aspect_to_context,
    astrological_subject_to_context,
    dual_chart_data_to_context,
    element_distribution_to_context,
    house_comparison_to_context,
    kerykeion_point_to_context,
    lunar_phase_to_context,
    midpoints_to_context,
    moon_phase_overview_to_context,
    point_in_house_to_context,
    quality_distribution_to_context,
    single_chart_data_to_context,
    solar_arc_to_context,
    to_context,
    transit_moment_to_context,
    transits_time_range_to_context,
)
from kerykeion.context.serializer import (  # noqa: E402
    to_context as direct_to_context,
)


def make_subject():
    from kerykeion import AstrologicalSubjectFactory

    return AstrologicalSubjectFactory.from_birth_data(
        "Rome", 1990, 6, 15, 14, 30, lng=12.5, lat=41.9,
        tz_str="Europe/Rome", online=False,
    )


class PublicContextTests(unittest.TestCase):
    """Public context ingress preserves the pinned serializer contract."""

    def test_export_surface(self):
        self.assertIs(to_context, direct_to_context)
        self.assertIs(kerykeion.to_context, to_context)
        self.assertIn("to_context", kerykeion.__all__)
        self.assertEqual(
            list(kerykeion.context.__all__),
            [
                "to_context",
                "kerykeion_point_to_context",
                "lunar_phase_to_context",
                "aspect_to_context",
                "point_in_house_to_context",
                "house_comparison_to_context",
                "element_distribution_to_context",
                "quality_distribution_to_context",
                "astrological_subject_to_context",
                "single_chart_data_to_context",
                "dual_chart_data_to_context",
                "transit_moment_to_context",
                "transits_time_range_to_context",
                "moon_phase_overview_to_context",
                "solar_arc_to_context",
                "midpoints_to_context",
            ],
        )

    def test_point_converter_live_sun(self):
        subject = make_subject()
        xml = kerykeion_point_to_context(subject.sun)
        self.assertTrue(xml.startswith('<point name="Sun"'))
        self.assertIn('sign="', xml)
        # Abbreviated pin signs are expanded to full names.
        self.assertNotIn('sign="Cap"', xml)
        self.assertTrue(xml.endswith(" />"))
        self.assertIn('motion="', xml)
        self.assertIn('speed="', xml)

    def test_point_converter_omits_none_fields(self):
        subject = make_subject()
        bare = subject.sun.model_copy(
            update={"house": None, "retrograde": None, "speed": None, "declination": None}
        )
        xml = kerykeion_point_to_context(bare)
        self.assertNotIn("house=", xml)
        self.assertNotIn("motion=", xml)
        self.assertNotIn("speed=", xml)
        self.assertNotIn("declination=", xml)
        self.assertIn('name="Sun"', xml)

    def test_lunar_phase_converter(self):
        subject = make_subject()
        xml = lunar_phase_to_context(subject.lunar_phase)
        self.assertTrue(xml.startswith("<lunar_phase "))
        self.assertIn('name="', xml)
        self.assertIn("degrees_between=", xml)

    def test_aspect_natal_synastry_transit_shapes(self):
        from kerykeion import AstrologicalSubjectFactory
        from kerykeion.aspects import AspectsFactory

        first = AstrologicalSubjectFactory.from_birth_data(
            "John", 1990, 6, 15, 14, 30, lng=12.5, lat=41.9,
            tz_str="Europe/Rome", online=False,
        )
        second = AstrologicalSubjectFactory.from_birth_data(
            "Jane", 1992, 3, 2, 9, 15, lng=12.5, lat=41.9,
            tz_str="Europe/Rome", online=False,
        )
        natal_aspects = AspectsFactory.single_chart_aspects(first).aspects
        synastry_aspects = AspectsFactory.dual_chart_aspects(first, second).aspects
        self.assertGreater(len(natal_aspects), 0)
        natal_xml = aspect_to_context(natal_aspects[0])
        self.assertIn('movement="', natal_xml)
        self.assertGreater(len(synastry_aspects), 0)
        syn_xml = aspect_to_context(synastry_aspects[0], is_synastry=True)
        self.assertIn("p1_owner=", syn_xml)
        self.assertIn("p2_owner=", syn_xml)
        transit_xml = aspect_to_context(
            synastry_aspects[0], is_synastry=True, is_transit=True
        )
        self.assertIn('p2_owner="Transit"', transit_xml)

    def test_distribution_converters(self):
        from kerykeion.schemas.models import (
            ElementDistributionModel,
            QualityDistributionModel,
        )

        element = ElementDistributionModel(
            fire=4.0, earth=3.0, air=2.0, water=1.0,
            fire_percentage=40, earth_percentage=30,
            air_percentage=20, water_percentage=10,
        )
        xml = element_distribution_to_context(element)
        self.assertEqual(
            xml,
            '<element_distribution fire="40%" earth="30%" air="20%" water="10%" />',
        )
        quality = QualityDistributionModel(
            cardinal=5.0, fixed=3.0, mutable=2.0,
            cardinal_percentage=50, fixed_percentage=30, mutable_percentage=20,
        )
        self.assertEqual(
            quality_distribution_to_context(quality),
            '<quality_distribution cardinal="50%" fixed="30%" mutable="20%" />',
        )

    def test_dispatcher_routes_subject_and_point(self):
        subject = make_subject()
        chart_xml = to_context(subject)
        self.assertTrue(chart_xml.startswith('<chart name="Rome">'))
        self.assertIn("<birth_data ", chart_xml)
        point_xml = to_context(subject.sun)
        self.assertEqual(point_xml, kerykeion_point_to_context(subject.sun))
        direct_xml = astrological_subject_to_context(subject)
        self.assertEqual(chart_xml, direct_xml)

    def test_dispatcher_empty_list_and_unknown_type(self):
        self.assertIn(
            "<midpoints_analysis",
            midpoints_to_context([]),
        )
        with self.assertRaises(TypeError) as empty:
            to_context([])
        self.assertIn("ambiguous", str(empty.exception))
        with self.assertRaises(TypeError) as unknown:
            to_context(object())
        self.assertIn("Unsupported model type", str(unknown.exception))

    def test_live_subject_chart_contains_points_and_phase(self):
        subject = make_subject()
        xml = to_context(subject)
        self.assertIn('<point name="Sun"', xml)
        self.assertIn("<lunar_phase ", xml)
        self.assertIn("<houses", xml)

    def test_live_single_chart_data_dispatch(self):
        from kerykeion import AstrologicalSubjectFactory
        from kerykeion.chart_data.factory import ChartDataFactory

        subject = AstrologicalSubjectFactory.from_birth_data(
            "Rome", 1990, 6, 15, 14, 30, lng=12.5, lat=41.9,
            tz_str="Europe/Rome", online=False,
        )
        chart_data = ChartDataFactory.create_natal_chart_data(subject=subject)
        xml = to_context(chart_data)
        self.assertEqual(xml, single_chart_data_to_context(chart_data))
        self.assertIn("active_points", xml)


if __name__ == "__main__":
    unittest.main()
