"""Public sidtime0 arguments, selected results and session lifecycle."""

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


class Sidtime0InvocationTests(unittest.TestCase):
    def tearDown(self):
        if real_backend() == "swisseph":
            backend.ephe.select_analytical()
        else:
            backend.ephe.select_leb(str(DATA))

    def test_leb_required_numeric_day(self):
        backend.ephe.select_leb(str(DATA))
        with expect_public_failure(self, TypeError):
            backend.ephe.sidtime0()
        with expect_public_failure(self, TypeError):
            backend.ephe.sidtime0("2451545.0", 23.44, 0)

    def test_leb_required_numeric_angles(self):
        backend.ephe.select_leb(str(DATA))
        for angles in ((None, 0), (23.44, None), (23.44, "bad")):
            with self.subTest(angles=angles), expect_public_failure(self, TypeError):
                backend.ephe.sidtime0(JD, *angles)

    def test_public_keywords_and_exact_sdk_result(self):
        engine = real_backend()
        if engine == "swisseph":
            backend.ephe.select_analytical()
            keywords = {"tjdut": JD, "eps": 23.44, "nutation": 0}
        else:
            backend.ephe.select_leb(str(DATA))
            keywords = {"jd": JD, "obliquity": 23.44, "nutation": 0}
        for args, kwargs in (
            ([JD], {}), ([None], {}), ([JD, None], {}), ([JD, 23.44], {"nut": 0}),
        ):
            with self.subTest(args=args, kwargs=kwargs), expect_public_failure(self, TypeError):
                backend.ephe.sidtime0(*args, **kwargs)
        expected, = sdk_clock(engine, [("sidtime0", [], keywords)])
        self.assertEqual(backend.ephe.sidtime0(**keywords).hex(), expected)

    def test_leb_closed_handle_refuses_sidereal_time(self):
        backend.ephe.select_leb(str(DATA))
        backend.ephe.close()
        with expect_public_failure(self, backend.EpheSessionClosedError):
            backend.ephe.sidtime0(JD, 23.44, 0)


if __name__ == "__main__":
    unittest.main()
