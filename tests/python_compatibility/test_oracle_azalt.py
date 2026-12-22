"""Source LEB raw horizon/atmosphere parity; reference triples stay in memory."""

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
CASES = [(jd, flag, geo, pressure, temperature, coord)
         for jd in (2451545.0, 2460111.0208333335)
         for flag in (0, 1)
         for geo in ((12.5, 41.9, 0), (-58.4, -34.6, 1300), (0, 78, 50000))
         for pressure, temperature in ((0, 0), (1013.25, 15), (-1, -5))
         for coord in ((90, 10, 1), (270, -20, 0))]
DRIVER = """
import hashlib,json,sys
from pathlib import Path
source=Path(sys.argv[1]).resolve()
assert hashlib.sha256((source/'kerykeion/ephemeris_backend/backend.py').read_bytes()).hexdigest()==sys.argv[2]
sys.path.insert(0,str(source))
from kerykeion.ephemeris_backend.backend import ephe,BACKEND_NAME
import libephemeris
assert BACKEND_NAME=='libephemeris' and libephemeris.__version__=='3.2.1'
print(json.dumps([ephe.azalt(*args) for args in json.loads(sys.argv[3])]))
"""


@unittest.skipUnless(
    ORACLE_PYTHON and Path(ORACLE_PYTHON).is_file()
    and ORACLE_SOURCE and (Path(ORACLE_SOURCE) / "kerykeion/ephemeris_backend/backend.py").is_file()
    and DATA.is_file(), "requires immutable oracle and explicit existing Base LEB image",
)
class OracleAzaltTests(unittest.TestCase):
    def tearDown(self):
        backend.ephe.select_analytical()

    def test_complete_triples_frames_atmosphere_and_extreme_height(self):
        env = {key: value for key, value in os.environ.items() if not key.startswith("KERYKEION_")}
        env["PYTHONDONTWRITEBYTECODE"] = "1"
        proc = subprocess.run(
            [ORACLE_PYTHON, "-B", "-c", DRIVER, ORACLE_SOURCE, SOURCE_SHA, json.dumps(CASES)],
            cwd="/tmp", env=env, capture_output=True, text=True, timeout=120,
        )
        self.assertEqual(proc.returncode, 0, "raw horizon source oracle execution failed")
        expected = json.loads(proc.stdout)
        self.assertEqual(len(expected), len(CASES))
        backend.ephe.select_leb(str(DATA))
        maximum = 0.0
        for index, (args, source) in enumerate(zip(CASES, expected)):
            actual = backend.ephe.azalt(*args)
            self.assertIs(type(actual), tuple)
            self.assertEqual(len(actual), 3)
            for value, target in zip(actual, source):
                self.assertIs(type(value), float)
                delta = abs(value - target)
                maximum = max(maximum, delta)
                self.assertTrue(delta <= 1e-9, f"case {index}: horizon misses unchanged 1e-9 degree gate")
        print(f"azalt LEB oracle: {len(CASES)} triples/{len(CASES)*3} words; max_degrees={maximum:.6e}")


if __name__ == "__main__":
    unittest.main()
