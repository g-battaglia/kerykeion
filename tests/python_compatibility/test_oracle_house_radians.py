"""Finite complete-array raw-house comparison; no vectors retained.

Requires the immutable Kerykeion 6.0.3 source oracle and LibEphemeris 3.2.1.
The strict 1e-9 degree/per-day gate is not relaxed on auxiliary angles.
Native calls cannot import a Python astronomy engine. Only counts/maxima are
printed; reference arrays remain in subprocess memory, never fixtures/logs.
"""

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
JD = 2460111.0208333335
CASES = [(system,flags) for system in ('P','G','g','i')
         for flags in (8192,65536|8192)]
DRIVER = """
import hashlib, json, sys
from pathlib import Path
source = Path(sys.argv[1]).resolve()
assert hashlib.sha256((source / 'kerykeion/ephemeris_backend/backend.py').read_bytes()).hexdigest() == sys.argv[2]
sys.path.insert(0, str(source))
from kerykeion.ephemeris_backend.backend import ephe, BACKEND_NAME, ephemeris_session
import libephemeris
assert BACKEND_NAME == 'libephemeris'
assert libephemeris.__version__ == '3.2.1'
with ephemeris_session(zodiac_type='Sidereal', sidereal_mode='LAHIRI'):
    values = [ephe.houses_ex2(2460111.0208333335, 41.9, 12.5, system, flags)
              for system, flags in json.loads(sys.argv[3])]
print(json.dumps(values))
"""


@unittest.skipUnless(
    ORACLE_PYTHON and Path(ORACLE_PYTHON).is_file()
    and ORACLE_SOURCE and (Path(ORACLE_SOURCE) / "kerykeion/ephemeris_backend/backend.py").is_file()
    and DATA.is_file(), "needs immutable 3.2.1 oracle and existing Base LEB image",
)
class OracleHouseRadiansTests(unittest.TestCase):
    def tearDown(self):
        backend.ephe.select_analytical()

    def test_complete_arrays_match_source_for_finite_house_cases(self):
        env = {key: value for key, value in os.environ.items() if not key.startswith("KERYKEION_")}
        env["PYTHONDONTWRITEBYTECODE"] = "1"
        proc = subprocess.run(
            [ORACLE_PYTHON, "-B", "-c", DRIVER, ORACLE_SOURCE, SOURCE_SHA, json.dumps(CASES)],
            env=env, cwd="/tmp", capture_output=True, text=True, timeout=180,
        )
        self.assertEqual(proc.returncode, 0, "house-radian oracle execution failed")
        oracle = json.loads(proc.stdout)
        self.assertEqual(len(oracle), len(CASES))
        backend.ephe.select_leb(str(DATA))
        maximum = 0.0
        words = 0
        with backend.ephemeris_session(zodiac_type="Sidereal", sidereal_mode="LAHIRI"):
            for (system, flags), expected in zip(CASES, oracle):
                with self.subTest(system=system, flags=flags):
                    actual = backend.ephe.houses_ex2(JD, 41.9, 12.5, system, flags)
                    self.assertEqual(tuple(map(len, actual)), tuple(map(len, expected)))
                    self.assertEqual(backend.ephe.houses_ex(JD, 41.9, 12.5, system, flags), actual[:2])
                    for channel, (native_part, source_part) in enumerate(zip(actual, expected)):
                        for index, (native_word, source_word) in enumerate(zip(native_part, source_part)):
                            delta = abs(native_word - source_word)
                            maximum = max(maximum, delta)
                            words += 1
                            self.assertTrue(delta <= 1e-9,
                                            f"{system}/{flags}: channel {channel} word {index} exceeds strict gate")
        print(f"house-radian oracle: {len(CASES)} cases, {words} words, max={maximum:.6e}")


if __name__ == "__main__":
    unittest.main()
