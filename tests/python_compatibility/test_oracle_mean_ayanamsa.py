"""Finite mean-UT offset proof against immutable source; no stored vectors."""

import importlib.abc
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
CASES = [(jd, mode) for jd in (2451545.0, 2460111.0208333335)
         for mode in ("default", "FAGAN_BRADLEY", "LAHIRI", "USER")]
DRIVER = """
import hashlib,json,sys
from pathlib import Path
source=Path(sys.argv[1]).resolve()
assert hashlib.sha256((source/'kerykeion/ephemeris_backend/backend.py').read_bytes()).hexdigest()==sys.argv[2]
sys.path.insert(0,str(source))
from kerykeion.ephemeris_backend.backend import ephe,ephemeris_session,BACKEND_NAME
import libephemeris
assert BACKEND_NAME=='libephemeris' and libephemeris.__version__=='3.2.1'
values=[]
for jd,mode in json.loads(sys.argv[3]):
    if mode=='default': values.append(ephe.get_ayanamsa_ut(jd))
    else:
        options=dict(zodiac_type='Sidereal',sidereal_mode=mode)
        if mode=='USER': options.update(custom_ayanamsa_t0=2451545.0,custom_ayanamsa_ayan_t0=24.0)
        with ephemeris_session(**options): values.append(ephe.get_ayanamsa_ut(jd))
print(json.dumps(values))
"""


@unittest.skipUnless(
    ORACLE_PYTHON and Path(ORACLE_PYTHON).is_file()
    and ORACLE_SOURCE and (Path(ORACLE_SOURCE) / "kerykeion/ephemeris_backend/backend.py").is_file()
    and DATA.is_file(), "requires immutable oracle and explicit existing Base LEB image",
)
class OracleMeanAyanamsaTests(unittest.TestCase):
    def tearDown(self):
        backend.ephe.select_analytical()

    def test_eight_mean_ut_cases_at_unchanged_degree_budget(self):
        env = {key: value for key, value in os.environ.items() if not key.startswith("KERYKEION_")}
        env["PYTHONDONTWRITEBYTECODE"] = "1"
        proc = subprocess.run(
            [ORACLE_PYTHON, "-B", "-c", DRIVER, ORACLE_SOURCE, SOURCE_SHA, json.dumps(CASES)],
            cwd="/tmp", env=env, capture_output=True, text=True, timeout=120,
        )
        self.assertEqual(proc.returncode, 0, "mean-UT source oracle execution failed")
        expected = json.loads(proc.stdout)
        self.assertEqual(len(expected), len(CASES))
        backend.ephe.select_leb(str(DATA))
        maximum = 0.0
        for index, ((jd, mode), source) in enumerate(zip(CASES, expected)):
            if mode == "default":
                actual = backend.ephe.get_ayanamsa_ut(jd)
            else:
                options = dict(zodiac_type="Sidereal", sidereal_mode=mode)
                if mode == "USER":
                    options.update(custom_ayanamsa_t0=2451545.0, custom_ayanamsa_ayan_t0=24.0)
                with backend.ephemeris_session(**options):
                    actual = backend.ephe.get_ayanamsa_ut(jd)
            delta = abs(actual - source)
            maximum = max(maximum, delta)
            self.assertTrue(delta <= 1e-9, f"case {index}: mean misses unchanged 1e-9 degree gate")
        print(f"mean-UT oracle: {len(CASES)} cases; max_degrees={maximum:.6e}")


if __name__ == "__main__":
    unittest.main()
