"""Public composite geometry and invalid input contracts, without renderer mocks."""

import math
import unittest

from kerykeion import AstrologicalSubjectFactory, CompositeSubjectFactory
from kerykeion.dominants.utils import part_of_fortune_degree
from kerykeion.schemas import KerykeionException
from kerykeion.utilities.core import (
    cusps_are_a_house_division,
    get_kerykeion_point_from_degree,
    house_spans,
)


class GeometryEdges(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.place = dict(lng=12.4964, lat=41.9028, tz_str="Europe/Rome", online=False)
        birth = AstrologicalSubjectFactory.from_birth_data
        cls.first = birth("A", 1990, 6, 15, 12, 0, **cls.place)
        cls.second = birth("B", 1985, 3, 10, 4, 20, **cls.place)

    def test_midpoint_fortune_uses_the_day_formula_without_a_birth_time(self):
        chart = CompositeSubjectFactory(self.first, self.second).get_midpoint_composite_subject_model()
        self.assertIsNone(chart.is_diurnal)
        self.assertIsNone(chart.pars_fortunae)
        expected = (chart.ascendant.abs_pos + chart.moon.abs_pos - chart.sun.abs_pos) % 360.0
        self.assertEqual(part_of_fortune_degree(chart), expected)
        self.assertIsNone(part_of_fortune_degree(chart.model_copy(update={"moon": None})))

    def test_required_text_cannot_be_explicitly_null(self):
        with self.assertRaisesRegex(KerykeionException, "house anchor"):
            CompositeSubjectFactory(self.first, self.second, house_anchor=None)
        with self.assertRaisesRegex(KerykeionException, "ISO UTC timestamp"):
            AstrologicalSubjectFactory.from_iso_utc_time("A", None, **self.place)

    def test_invalid_point_longitudes_are_domain_errors(self):
        for value in (math.inf, -math.inf, math.nan):
            with self.subTest(value=value), self.assertRaisesRegex(KerykeionException, "Degrees"):
                get_kerykeion_point_from_degree(value, "Sun", "AstrologicalPoint")

    def test_rounded_full_turn_does_not_reverse_one_house(self):
        ring = [30.0 * index for index in range(12)]
        ring[5] = math.nextafter(ring[4], 0.0)
        for cusps, reverse in ((ring, False), (ring[::-1], True)):
            with self.subTest(reverse=reverse):
                widths, directions = house_spans(cusps)
                self.assertEqual(directions, [reverse] * 12)
                self.assertEqual(min(widths), 0.0)
                self.assertFalse(cusps_are_a_house_division(cusps))
