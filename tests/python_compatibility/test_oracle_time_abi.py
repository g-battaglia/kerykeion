"""Finite source-name/default calendar and sidereal-time ABI comparison.

Reference values stay in subprocess memory. This proves only the listed
calendar/default and apparent/custom sidereal-time cases, not broad
full default-product/scientific acceptance.
"""

import importlib.abc
import inspect
import json
import os
from pathlib import Path
import subprocess
import sys
import unittest


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion.ephemeris_backend import backend  # noqa: E402

ORACLE_PYTHON = os.environ.get("KERYKEION_ORACLE_PYTHON", "")
ORACLE_SOURCE = os.environ.get("KERYKEION_ORACLE_SOURCE", "")
SOURCE_SHA = "cf0526dccde5d382f764ac73dec0e12a3af4aca13c4b52d7fb14abd20e39f4e2"
DATA = Path(os.environ.get("KERYKEION_LEB_FILE", Path.home() / ".libephemeris/leb/base_core.leb2"))
CASES = [
    ("julday", [2000, 1, 1], {}),
    ("julday", [0, 1, 1], {}),
    ("julday", [-550, 10, 7], {"cal": 0}),
    ("julday", [], {"year": 2023, "month": 6, "day": 15, "hour": 14.5, "cal": 1}),
    ("revjul", [2451545.0], {}),
    ("revjul", [], {"jd": 1721426.0, "cal": 1}),
    ("revjul", [1520422.0], {"cal": 0}),
] + [("sidtime", [jd], {"longitude": longitude})
     for jd in (2451545.0, 2460111.0208333335)
     for longitude in (0.0, 12.5, -75.0, 360.0)] + [
    ("sidtime", [2460111.0208333335], {"obliquity": 23.4}),
    ("sidtime", [2460111.0208333335], {"nutation": 0.0}),
    ("sidtime", [2460111.0208333335, 12.5, 23.4, 0.0], {}),
    ("sidtime0", [2460111.0208333335, 23.4, 0.0], {}),
    ("sidtime0", [2451545.0, 23.44, -0.005], {}),
    ("deltat", [], {"tjdut": 2451545.0}),
    ("deltat", [2460111.0208333335], {}),
]
DRIVER = """
import hashlib, inspect, json, sys
from pathlib import Path
source = Path(sys.argv[1]).resolve()
assert hashlib.sha256((source / 'kerykeion/ephemeris_backend/backend.py').read_bytes()).hexdigest() == sys.argv[2]
sys.path.insert(0, str(source))
from kerykeion.ephemeris_backend.backend import ephe, BACKEND_NAME
import libephemeris
assert BACKEND_NAME == 'libephemeris'
assert libephemeris.__version__ == '3.2.1'
values = [getattr(ephe, name)(*args, **kwargs) for name, args, kwargs in json.loads(sys.argv[3])]
signatures = {name: [(key, None if value.default is inspect.Parameter.empty else value.default)
                    for key, value in inspect.signature(getattr(ephe, name)).parameters.items()]
              for name in ('julday', 'revjul', 'sidtime', 'sidtime0', 'deltat')}
print(json.dumps({'values': values, 'signatures': signatures}))
"""


@unittest.skipUnless(
    ORACLE_PYTHON and Path(ORACLE_PYTHON).is_file()
    and ORACLE_SOURCE and (Path(ORACLE_SOURCE) / "kerykeion/ephemeris_backend/backend.py").is_file()
    and DATA.is_file(), "needs immutable 3.2.1 oracle and existing Base LEB image",
)
class OracleTimeAbiTests(unittest.TestCase):
    def tearDown(self):
        backend.ephe.select_analytical()

    def test_source_signatures_defaults_and_twenty_two_finite_cases(self):
        env = {key: value for key, value in os.environ.items() if not key.startswith("KERYKEION_")}
        env["PYTHONDONTWRITEBYTECODE"] = "1"
        proc = subprocess.run(
            [ORACLE_PYTHON, "-B", "-c", DRIVER, ORACLE_SOURCE, SOURCE_SHA, json.dumps(CASES)],
            env=env, cwd="/tmp", capture_output=True, text=True, timeout=120,
        )
        self.assertEqual(proc.returncode, 0, "time ABI oracle execution failed")
        oracle = json.loads(proc.stdout)
        for name, source_signature in oracle["signatures"].items():
            signature = [[key, None if value.default is inspect.Parameter.empty else value.default]
                         for key, value in inspect.signature(getattr(backend.ephe, name)).parameters.items()]
            self.assertEqual(signature, source_signature)
        backend.ephe.select_leb(str(DATA))
        maximum_sidereal_degrees = 0.0
        for index, ((name, args, kwargs), expected) in enumerate(zip(CASES, oracle["values"])):
            with self.subTest(case=index, function=name):
                actual = getattr(backend.ephe, name)(*args, **kwargs)
                if name in ("sidtime", "sidtime0"):
                    delta = abs(actual - expected) * 15.0
                    maximum_sidereal_degrees = max(maximum_sidereal_degrees, delta)
                    self.assertTrue(delta <= 1e-9, f"case {index}: sidereal hours miss strict angular gate")
                elif name == "revjul":
                    self.assertEqual(tuple(expected[:3]), actual[:3])
                    self.assertTrue(actual[3] == expected[3], f"case {index}: civil hour differs")
                else:
                    self.assertTrue(actual == expected, f"case {index}: day-valued output differs")
        print(f"time ABI oracle: {len(CASES)} cases, max_sidereal_degrees={maximum_sidereal_degrees:.6e}")


if __name__ == "__main__":
    unittest.main()
