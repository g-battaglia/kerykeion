"""Public sidereal time, optional angles and argument refusals."""

import importlib.abc
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from compatibility_paths import LEB_FILE as DATA, real_backend
from failures import expect_public_failure
from sidtime_sdk_support import sdk_clock


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(fullname)


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion.ephemeris_backend import backend

JD = 2451545.0


class SidtimeInvocationTests(unittest.TestCase):
    def tearDown(self):
        if real_backend() == "swisseph":
            backend.ephe.select_analytical()
        else:
            backend.ephe.select_leb(str(DATA))

    def test_leb_required_numeric_day(self):
        backend.ephe.select_leb(str(DATA))
        with expect_public_failure(self, TypeError):
            backend.ephe.sidtime()
        for day in (None, "2451545.0"):
            with self.subTest(day=day), expect_public_failure(self, TypeError):
                backend.ephe.sidtime(day)

    def test_selected_day_keyword_and_exact_sdk_result(self):
        engine = real_backend()
        day_key = "tjdut" if engine == "swisseph" else "jd"
        foreign_key = "jd" if engine == "swisseph" else "tjdut"
        if engine == "swisseph":
            backend.ephe.select_analytical()
        else:
            backend.ephe.select_leb(str(DATA))
        with expect_public_failure(self, TypeError):
            backend.ephe.sidtime(**{foreign_key: JD})
        with expect_public_failure(self, TypeError):
            backend.ephe.sidtime(None)
        expected, = sdk_clock(engine, [("sidtime", [], {day_key: JD})])
        self.assertEqual(backend.ephe.sidtime(**{day_key: JD}).hex(), expected)

    def test_leb_longitude_or_single_angle_matches_sdk(self):
        backend.ephe.select_leb(str(DATA))
        requests = [
            ("sidtime", [JD], {"longitude": 30.0}),
            ("sidtime", [JD], {"obliquity": 23.44}),
            ("sidtime", [JD], {"nutation": 0.01}),
        ]
        expected = sdk_clock("libephemeris", requests)
        actual = [getattr(backend.ephe, name)(*args, **kwargs).hex()
                  for name, args, kwargs in requests]
        self.assertEqual(actual, expected)

    def test_leb_refuses_nonnumeric_custom_angles(self):
        backend.ephe.select_leb(str(DATA))
        for angles in (("bad", 0), (23.44, "bad")):
            with self.subTest(angles=angles), expect_public_failure(self, TypeError):
                backend.ephe.sidtime(JD, 0, *angles)

    def test_selected_custom_sidtime0_matches_sdk(self):
        engine = real_backend()
        if engine == "swisseph":
            backend.ephe.select_analytical()
        else:
            backend.ephe.select_leb(str(DATA))
        expected, = sdk_clock(engine, [("sidtime0", [JD, 23.44, 0], {})])
        self.assertEqual(backend.ephe.sidtime0(JD, 23.44, 0).hex(), expected)

    def test_swiss_sidtime_extension_preserves_longitude_and_scalar_admission(self):
        if real_backend() == "swisseph":
            backend.ephe.select_analytical()
        else:
            backend.ephe.select_leb(str(DATA))
        day = "tjdut" if real_backend() == "swisseph" else "jd"
        hours = backend.ephe.sidtime(JD)
        self.assertEqual(backend.ephe.sidtime(JD, 12.5), (hours + 12.5 / 15.0) % 24.0)
        self.assertEqual(backend.ephe.sidtime(**{day: JD, "longitude": 0.0}), hours)
        self.assertEqual(backend.ephe.sidtime(JD, obliquity=None, nutation=None), hours)
        self.assertEqual(backend.ephe.sidtime(JD, 0, 23.44, 0), backend.ephe.sidtime0(JD, 23.44, 0))
        for args, kwargs in (
            ((JD, 0, 23.44, 0, 1), {}),
            ((JD,), {"longitude": None}),
            ((JD, 0, "bad", 0), {}),
            ((JD, 0, 23.44, "bad"), {}),
        ):
            with self.subTest(args=args, kwargs=kwargs), expect_public_failure(self, TypeError):
                backend.ephe.sidtime(*args, **kwargs)
        foreign = "jd" if day == "tjdut" else "tjdut"
        for key, value in (("longitude", 12.5), ("obliquity", 23.44), ("nutation", 0.01)):
            with self.subTest(key=key), expect_public_failure(self, TypeError):
                backend.ephe.sidtime(**{foreign: JD, key: value})


if __name__ == "__main__":
    unittest.main()
