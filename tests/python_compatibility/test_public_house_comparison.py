"""Installed public house-comparison checks, not full Python 1:1 acceptance.

Exercises the public ``kerykeion.house_comparison`` ingress through the
installed wheel: export surface (factory plus top-level re-export), live
offline bidirectional analysis, projection consistency with the landed
utilities facade, cusp coverage, active-point filtering, copy-on-store
defaults and mixed-frame refusal. No Python astronomy engine is imported;
the overlay is pure house arithmetic over already-served subjects, which
is not default LibEphemeris parity. Remaining families (primary
directions, astro-cartography, relationship and the other mapped
families) stay open.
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
import kerykeion.house_comparison  # noqa: E402
from kerykeion.house_comparison import HouseComparisonFactory  # noqa: E402
from kerykeion.house_comparison.factory import (  # noqa: E402
    HouseComparisonFactory as DirectFactory,
)
from kerykeion.house_comparison.utils import (  # noqa: E402
    calculate_cusps_in_reciprocal_houses,
    calculate_points_in_reciprocal_houses,
)


def make_subject(name, day):
    from kerykeion import AstrologicalSubjectFactory

    return AstrologicalSubjectFactory.from_birth_data(
        name, 1990, 6, day, 14, 30, lng=12.5, lat=41.9,
        tz_str="Europe/Rome", online=False,
    )


class PublicHouseComparisonTests(unittest.TestCase):
    """Public house-comparison ingress preserves the pinned overlay contract."""

    def test_export_surface(self):
        self.assertIs(HouseComparisonFactory, DirectFactory)
        self.assertIs(kerykeion.HouseComparisonFactory, HouseComparisonFactory)
        self.assertIn("HouseComparisonFactory", kerykeion.__all__)
        self.assertEqual(
            list(kerykeion.house_comparison.__all__), ["HouseComparisonFactory"]
        )

    def test_live_bidirectional_names(self):
        first = make_subject("Rome A", 15)
        second = make_subject("Rome B", 16)
        result = HouseComparisonFactory(first, second).get_house_comparison()
        self.assertEqual(result.first_subject_name, "Rome A")
        self.assertEqual(result.second_subject_name, "Rome B")
        self.assertTrue(len(result.first_points_in_second_houses) > 0)
        self.assertTrue(len(result.second_points_in_first_houses) > 0)
        self.assertEqual(len(result.first_cusps_in_second_houses), 12)
        self.assertEqual(len(result.second_cusps_in_first_houses), 12)

    def test_projection_matches_utilities(self):
        from kerykeion.utilities.core import (
            get_house_number,
            get_houses_list,
            get_planet_house,
        )

        first = make_subject("Rome A", 15)
        second = make_subject("Rome B", 16)
        result = HouseComparisonFactory(first, second).get_house_comparison()
        cusps = [h.abs_pos for h in get_houses_list(second)]
        abs_by_name = {}
        for name in first.active_points:
            point = getattr(first, name.lower(), None)
            if point is not None:
                abs_by_name[point.name] = point.abs_pos
        for entry in result.first_points_in_second_houses:
            self.assertEqual(
                entry.projected_house_name,
                get_planet_house(abs_by_name[entry.point_name], cusps),
            )
            self.assertEqual(
                entry.projected_house_number,
                get_house_number(entry.projected_house_name),
            )
            self.assertEqual(entry.projected_house_owner_name, "Rome B")
            self.assertEqual(entry.point_owner_name, "Rome A")

    def test_owner_house_matches_point_model(self):
        first = make_subject("Rome A", 15)
        second = make_subject("Rome B", 16)
        result = HouseComparisonFactory(first, second).get_house_comparison()
        by_name = {}
        for name in first.active_points:
            point = getattr(first, name.lower(), None)
            if point is not None and getattr(point, "house", None):
                by_name[point.name] = point.house
        seen = 0
        for entry in result.first_points_in_second_houses:
            if entry.point_name in by_name:
                self.assertEqual(entry.point_owner_house_name, by_name[entry.point_name])
                seen += 1
        self.assertGreater(seen, 0)

    def test_cusp_ordinals_are_positions(self):
        first = make_subject("Rome A", 15)
        second = make_subject("Rome B", 16)
        result = HouseComparisonFactory(first, second).get_house_comparison()
        for index, entry in enumerate(result.first_cusps_in_second_houses, start=1):
            self.assertEqual(entry.point_owner_house_number, index)
            self.assertEqual(entry.point_owner_name, "Rome A")
            self.assertEqual(entry.projected_house_owner_name, "Rome B")

    def test_active_points_filter(self):
        first = make_subject("Rome A", 15)
        second = make_subject("Rome B", 16)
        result = HouseComparisonFactory(first, second, active_points=["Sun", "Moon"]).get_house_comparison()
        names = {e.point_name for e in result.first_points_in_second_houses}
        self.assertTrue(names <= {"Sun", "Moon"})
        self.assertTrue(len(names) > 0)

    def test_utils_direct_match_factory(self):
        first = make_subject("Rome A", 15)
        second = make_subject("Rome B", 16)
        factory = HouseComparisonFactory(first, second)
        result = factory.get_house_comparison()
        direct = calculate_points_in_reciprocal_houses(
            first, second, factory.active_points
        )
        self.assertEqual(len(direct), len(result.first_points_in_second_houses))
        direct_cusps = calculate_cusps_in_reciprocal_houses(first, second)
        self.assertEqual(len(direct_cusps), 12)

    def test_copy_on_store_default(self):
        from kerykeion.settings.config_constants import DEFAULT_ACTIVE_POINTS

        before = list(DEFAULT_ACTIVE_POINTS)
        first = make_subject("Rome A", 15)
        second = make_subject("Rome B", 16)
        factory = HouseComparisonFactory(first, second)
        factory.active_points.append("Sun")
        self.assertEqual(list(DEFAULT_ACTIVE_POINTS), before)

    def test_mixed_frame_refused(self):
        from kerykeion import AstrologicalSubjectFactory
        from kerykeion.schemas.exceptions import KerykeionException

        tropical = AstrologicalSubjectFactory.from_birth_data(
            "Rome", 1990, 6, 15, 14, 30, lng=12.5, lat=41.9,
            tz_str="Europe/Rome", online=False, zodiac_type="Tropical",
        )
        sidereal = AstrologicalSubjectFactory.from_birth_data(
            "Rome", 1990, 6, 15, 14, 30, lng=12.5, lat=41.9,
            tz_str="Europe/Rome", online=False, zodiac_type="Sidereal",
        )
        with self.assertRaises(KerykeionException):
            HouseComparisonFactory(tropical, sidereal)

    def test_top_level_identity(self):
        self.assertIs(kerykeion.HouseComparisonFactory, DirectFactory)


if __name__ == "__main__":
    unittest.main()
