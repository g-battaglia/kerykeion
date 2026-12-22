"""Installed GeoNames username-resolution checks (step 3b-4, fetch update 3b-6).

Exercises the source-exact username surface on all three public ingress
entry points: environment/default resolution, the shared-default warning
text and logger routing, the suppress flag, and deterministic fetch failure
on every online path (using synthetic native cache records).
Runs against the installed wheel; no Python astronomy engine
is imported and no network is touched.
"""

import importlib.abc
import os
import sys
import unittest
from unittest import mock


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """A Python engine import is an error, not a permitted hidden fallback."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion import AstrologicalSubjectFactory  # noqa: E402
from kerykeion.astrological_subject import factory as factory_mod  # noqa: E402
from iso_current_support import cached_geonames  # noqa: E402
from kerykeion.schemas.exceptions import KerykeionException  # noqa: E402

LOGGER = "kerykeion.astrological_subject.factory"


def birth_kwargs(**overrides):
    base = dict(name="Uname", year=2023, month=6, day=15, hour=12, minute=0,
                city="Rome", nation="IT", online=True)
    base.update(overrides)
    return base


class FactoryUsernameTests(unittest.TestCase):
    """Username resolution and warning parity with the pinned factory."""

    def test_constants_match_source(self):
        self.assertEqual(factory_mod.DEFAULT_GEONAMES_USERNAME, "century.boy")
        self.assertEqual(factory_mod.GEONAMES_USERNAME_ENV_VAR,
                         "KERYKEION_GEONAMES_USERNAME")
        self.assertEqual(factory_mod.DEFAULT_GEONAMES_CACHE_EXPIRE_AFTER_DAYS, 30)
        self.assertIn("NO GEONAMES USERNAME SET!",
                      factory_mod.GEONAMES_DEFAULT_USERNAME_WARNING)
        self.assertIn("KERYKEION_GEONAMES_USERNAME",
                      factory_mod.GEONAMES_DEFAULT_USERNAME_WARNING)

    def test_get_username_prefers_environment(self):
        for cached, environment in (("env-user", "env-user"), ("century.boy", "")):
            with self.subTest(username=cached):
                with cached_geonames(username=cached, environment_username=environment):
                    subject = AstrologicalSubjectFactory.from_birth_data(
                        **birth_kwargs(suppress_geonames_warning=True))
                self.assertEqual(subject.tz_str, "Europe/Rome")

    def test_birth_warns_on_default_then_fetch_fails_deterministically(self):
        with cached_geonames(username="century.boy", environment_username="", payload={}, coordinates=None):
            with self.assertLogs(LOGGER, level="WARNING") as logs:
                with self.assertRaises(KerykeionException) as ctx:
                    AstrologicalSubjectFactory.from_birth_data(
                        **birth_kwargs())
        self.assertIn("NO GEONAMES USERNAME SET!", "\n".join(logs.output))
        self.assertIn("Missing data from geonames", str(ctx.exception))

    def test_birth_suppress_flag_silences_warning(self):
        with cached_geonames(username="century.boy", environment_username="", payload={}, coordinates=None):
            with self.assertNoLogs(LOGGER, level="WARNING"):
                with self.assertRaises(KerykeionException) as ctx:
                    AstrologicalSubjectFactory.from_birth_data(
                        **birth_kwargs(suppress_geonames_warning=True))
        self.assertIn("Missing data from geonames", str(ctx.exception))

    def test_birth_explicit_username_never_warns(self):
        with cached_geonames(payload={}, coordinates=None, environment_username="unused-user"):
            with self.assertNoLogs(LOGGER, level="WARNING"):
                with self.assertRaises(KerykeionException) as ctx:
                    AstrologicalSubjectFactory.from_birth_data(
                        **birth_kwargs(geonames_username="custom-user"))
        self.assertIn("Missing data from geonames", str(ctx.exception))

    def test_birth_env_username_never_warns(self):
        with cached_geonames(username="env-user", payload={}, coordinates=None):
            with self.assertNoLogs(LOGGER, level="WARNING"):
                with self.assertRaises(KerykeionException) as ctx:
                    AstrologicalSubjectFactory.from_birth_data(
                        **birth_kwargs())
        self.assertIn("Missing data from geonames", str(ctx.exception))

    def test_birth_offline_never_resolves_or_warns(self):
        with mock.patch.dict(os.environ, {"KERYKEION_GEONAMES_USERNAME": "env-user"}):
            with self.assertNoLogs(LOGGER, level="WARNING"):
                with self.assertRaises(KerykeionException) as ctx:
                    AstrologicalSubjectFactory.from_birth_data(
                        **birth_kwargs(online=False))
        self.assertIn("offline mode", str(ctx.exception).lower())

    def test_birth_online_complete_never_warns(self):
        with self.assertNoLogs(LOGGER, level="WARNING"):
            subject = AstrologicalSubjectFactory.from_birth_data(
                name="Uname", year=2023, month=6, day=15, hour=12, minute=0,
                lng=12.5, lat=41.9, tz_str="Europe/Rome", online=True)
        self.assertIsNotNone(subject.sun)

    def test_iso_warns_on_default_then_fetch_fails_deterministically(self):
        with cached_geonames(username="century.boy", environment_username="", payload={}, coordinates=None):
            with self.assertLogs(LOGGER, level="WARNING") as logs:
                with self.assertRaises(KerykeionException) as ctx:
                    AstrologicalSubjectFactory.from_iso_utc_time(
                        name="Uname", iso_utc_time="2023-06-15T12:00:00Z",
                        city="Rome", nation="IT", tz_str="Europe/Rome",
                        online=True)
        self.assertIn("NO GEONAMES USERNAME SET!", "\n".join(logs.output))
        self.assertIn("Missing data from geonames", str(ctx.exception))

    def test_iso_env_username_never_warns(self):
        with cached_geonames(username="env-user", payload={}, coordinates=None):
            with self.assertNoLogs(LOGGER, level="WARNING"):
                with self.assertRaises(KerykeionException) as ctx:
                    AstrologicalSubjectFactory.from_iso_utc_time(
                        name="Uname", iso_utc_time="2023-06-15T12:00:00Z",
                        city="Rome", nation="IT", tz_str="Europe/Rome",
                        online=True)
        self.assertIn("Missing data from geonames", str(ctx.exception))

    def test_current_warns_on_default_then_fetch_fails_deterministically(self):
        with cached_geonames(username="century.boy", environment_username="", payload={}, coordinates=None):
            with self.assertLogs(LOGGER, level="WARNING") as logs:
                with self.assertRaises(KerykeionException) as ctx:
                    AstrologicalSubjectFactory.from_current_time(
                        name="Uname", city="Rome", nation="IT", online=True)
        self.assertIn("NO GEONAMES USERNAME SET!", "\n".join(logs.output))
        self.assertIn("Missing data from geonames", str(ctx.exception))

    def test_current_explicit_username_never_warns(self):
        with cached_geonames(payload={}, coordinates=None, environment_username="unused-user"):
            with self.assertNoLogs(LOGGER, level="WARNING"):
                with self.assertRaises(KerykeionException) as ctx:
                    AstrologicalSubjectFactory.from_current_time(
                        name="Uname", city="Rome", nation="IT", online=True,
                        geonames_username="custom-user")
        self.assertIn("Missing data from geonames", str(ctx.exception))


if __name__ == "__main__":
    unittest.main()
