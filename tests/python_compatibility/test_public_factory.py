"""Installed public-factory ingress checks, not full Python 1:1 acceptance.

Exercises the public ``AstrologicalSubjectFactory.from_birth_data`` offline
path through the installed wheel: signature/default preservation,
``seconds=None`` clock behavior, input rejection, offline gating and
mutable Pydantic result behavior. No Python astronomy engine is imported;
astronomy executes in the explicitly selected native analytical session,
which is not default LibEphemeris parity.
"""

from datetime import datetime, timezone
import importlib.abc
import inspect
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
from kerykeion.schemas.exceptions import KerykeionException  # noqa: E402
from kerykeion.schemas.models import AstrologicalSubjectModel  # noqa: E402
from tests.python_compatibility.failures import assert_raises_public  # noqa: E402


def birth_input():
    """Finite ordinary offline case; scalar astronomical outputs stay ephemeral."""
    return dict(name="Contract", year=2023, month=6, day=15, hour=14, minute=30,
                lng=12.5, lat=41.9, tz_str="Europe/Rome", online=False,
                active_points=["Sun", "Moon"])


class PublicFactoryTests(unittest.TestCase):
    """Public offline ingress preserves the pinned factory contract."""

    def test_birth_signature_defaults_and_keyword_only_parameters(self):
        parameters = inspect.signature(AstrologicalSubjectFactory.from_birth_data).parameters
        self.assertEqual(parameters["name"].default, "Now")
        self.assertIs(parameters["online"].default, True)
        self.assertEqual(parameters["seconds"].default, 0)
        self.assertIs(parameters["seconds"].kind, inspect.Parameter.KEYWORD_ONLY)
        self.assertIsNone(parameters["_lmt_offset_seconds"].default)
        self.assertIsNone(parameters["active_points"].default)

    def test_seconds_none_uses_the_current_second_not_zero(self):
        before = int(datetime.now(timezone.utc).timestamp())
        implicit = AstrologicalSubjectFactory.from_birth_data(**birth_input(), seconds=None)
        after = int(datetime.now(timezone.utc).timestamp())
        local = datetime.fromisoformat(implicit.iso_formatted_local_datetime)
        self.assertEqual((local.year, local.month, local.day, local.hour, local.minute),
                         (2023, 6, 15, 14, 30))
        possible = {datetime.fromtimestamp(stamp, timezone.utc).second for stamp in range(before, after + 1)}
        self.assertIn(local.second, possible)
        explicit = AstrologicalSubjectFactory.from_birth_data(**birth_input(), seconds=local.second)
        self.assertEqual(implicit.model_dump(), explicit.model_dump())

    def test_complete_civil_input_keeps_default_zero_seconds(self):
        default = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        explicit = AstrologicalSubjectFactory.from_birth_data(**birth_input(), seconds=0)
        self.assertEqual(default.model_dump(), explicit.model_dump())
        self.assertTrue(default.iso_formatted_local_datetime.endswith("14:30:00+02:00"))

    def test_empty_active_point_selection_is_rejected(self):
        source = birth_input() | {"active_points": []}
        assert_raises_public(KerykeionException, lambda: AstrologicalSubjectFactory.from_birth_data(**source))

    def test_unknown_point_name_is_rejected(self):
        source = birth_input() | {"active_points": ["Sunn"]}
        assert_raises_public(KerykeionException, lambda: AstrologicalSubjectFactory.from_birth_data(**source))

    def test_offline_mode_requires_explicit_location(self):
        source = birth_input()
        del source["tz_str"]
        assert_raises_public(KerykeionException, lambda: AstrologicalSubjectFactory.from_birth_data(**source))

    def test_online_with_complete_location_preserves_explicit_inputs(self):
        offline = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        online = AstrologicalSubjectFactory.from_birth_data(**(birth_input() | {"online": True}))
        self.assertEqual(online.model_dump(), offline.model_dump())

    def test_tropical_with_sidereal_mode_is_rejected(self):
        source = birth_input()
        source["sidereal_mode"] = "LAHIRI"
        assert_raises_public(KerykeionException, lambda: AstrologicalSubjectFactory.from_birth_data(**source))

    def test_public_result_is_mutable_with_explicit_field_sets(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        self.assertIsInstance(subject, AstrologicalSubjectModel)
        self.assertEqual(subject.__class__.__module__, "kerykeion.schemas.models")
        self.assertIn("sun", subject.model_fields_set)
        self.assertIn("is_diurnal", subject.model_fields_set)
        self.assertIs(subject["sun"], subject.sun)
        subject["name"] = "Mutated"
        self.assertEqual(subject.name, "Mutated")
        self.assertEqual(subject.iso_formatted_local_datetime, "2023-06-15T14:30:00+02:00")
        self.assertEqual(subject.julian_day, 2460111.0208333335)
        self.assertFalse(any(name in sys.modules for name in ("libephemeris", "swisseph", "skyfield")))

    def test_legacy_star_name_redirects_with_warning(self):
        source = birth_input()
        source["active_points"] = ["Sun", "Moon", "Regulus"]
        with self.assertLogs("kerykeion.astrological_subject.factory", "WARNING") as logs:
            subject = AstrologicalSubjectFactory.from_birth_data(**source)
        self.assertTrue(any("redirecting them to active_fixed_stars" in record.getMessage()
                            for record in logs.records))
        # Native selected catalog now supplies the redirected star; keep the
        # original warning/point channel and verify actual native acquisition.
        self.assertEqual(len(subject.fixed_stars), 1)
        self.assertEqual(subject.fixed_stars[0].name, "Regulus")
        self.assertTrue(0 <= subject.sun.abs_pos < 360)


if __name__ == "__main__":
    unittest.main()
