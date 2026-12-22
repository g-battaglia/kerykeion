"""Installed factory facade-reuse and perspective-drop checks (step 3b-3).

Exercises source-exact behavior added when the public factory stopped
duplicating the canonical utilities: shared-facade timezone wording, and
perspective center-body / geocentric-only drops with source warning text.
Runs against the installed wheel; no Python astronomy engine is imported.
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
from kerykeion import AstrologicalSubjectFactory  # noqa: E402
from kerykeion.astrological_subject import factory as factory_mod  # noqa: E402
from kerykeion.schemas.exceptions import KerykeionException  # noqa: E402


def birth_input(**overrides):
    base = dict(name="Drops", year=2023, month=6, day=15, hour=12, minute=0,
                lng=12.5, lat=41.9, tz_str="Europe/Rome", online=False)
    base.update(overrides)
    return base


class FactoryFacadeDropsTests(unittest.TestCase):
    """Facade reuse and perspective drops preserve the pinned contract."""

    def test_timezone_rejection_uses_facade_wording(self):
        with self.assertRaises(KerykeionException) as ctx:
            AstrologicalSubjectFactory.from_birth_data(
                **birth_input(tz_str="Bad/Zone"))
        self.assertIn("Unknown timezone: 'Bad/Zone'", str(ctx.exception))

    def test_private_python_facade_helpers_are_retired(self):
        for name in ("_facade_safe_timezone", "_facade_localize_with_lmt",
                     "_facade_utc_to_local_with_lmt", "_facade_datetime_to_julian"):
            with self.subTest(name=name):
                self.assertFalse(hasattr(factory_mod, name))

    def test_heliocentric_drops_sun_with_warning(self):
        with self.assertLogs(
                "kerykeion.astrological_subject.factory",
                level="WARNING") as logs:
            subject = AstrologicalSubjectFactory.from_birth_data(
                **birth_input(perspective_type="Heliocentric",
                              active_points=["Sun", "Moon"]))
        self.assertIn("center body", "\n".join(logs.output))
        self.assertIn("'Heliocentric'", "\n".join(logs.output))
        self.assertIsNone(subject.sun)
        self.assertIsNotNone(subject.moon)

    def test_heliocentric_drops_geocentric_only_nodes_with_warning(self):
        with self.assertLogs(
                "kerykeion.astrological_subject.factory",
                level="WARNING") as logs:
            subject = AstrologicalSubjectFactory.from_birth_data(
                **birth_input(perspective_type="Heliocentric",
                              active_points=["Moon", "Mean_North_Lunar_Node"]))
        self.assertIn("geocentric-only points", "\n".join(logs.output))
        self.assertIsNotNone(subject.moon)
        self.assertIsNone(subject.mean_north_lunar_node)

    def test_geocentric_keeps_nodes_and_earth_drops(self):
        with self.assertLogs(
                "kerykeion.astrological_subject.factory",
                level="WARNING") as logs:
            subject = AstrologicalSubjectFactory.from_birth_data(
                **birth_input(active_points=["Earth", "Moon",
                                             "Mean_North_Lunar_Node"]))
        self.assertIn("center body", "\n".join(logs.output))
        self.assertIsNotNone(subject.mean_north_lunar_node)
        self.assertIsNotNone(subject.moon)
        self.assertIsNone(subject.earth)

    def test_only_center_body_raises(self):
        with self.assertRaises(KerykeionException) as ctx:
            AstrologicalSubjectFactory.from_birth_data(
                **birth_input(perspective_type="Heliocentric",
                              active_points=["Sun"]))
        self.assertIn("center", str(ctx.exception).lower())

    def test_only_geocentric_only_points_raise_outside_geocentric(self):
        with self.assertRaises(KerykeionException) as ctx:
            AstrologicalSubjectFactory.from_birth_data(
                **birth_input(perspective_type="Heliocentric",
                              active_points=["Mean_North_Lunar_Node"]))
        self.assertIn("geocentric-only", str(ctx.exception).lower())

    def test_empty_and_unknown_keep_precedence_over_drops(self):
        with self.assertRaises(KerykeionException):
            AstrologicalSubjectFactory.from_birth_data(
                **birth_input(perspective_type="Heliocentric",
                              active_points=[]))
        with self.assertRaises(KerykeionException):
            AstrologicalSubjectFactory.from_birth_data(
                **birth_input(perspective_type="Heliocentric",
                              active_points=["Sunn"]))


if __name__ == "__main__":
    unittest.main()
