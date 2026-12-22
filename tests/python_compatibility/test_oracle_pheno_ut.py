"""Full raw phenomena parity; reference arrays remain subprocess-memory only."""

import importlib.abc
import json
import math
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
from kerykeion import _native  # noqa: E402
from kerykeion.ephemeris_backend import backend  # noqa: E402

ORACLE_PYTHON = os.environ.get("KERYKEION_ORACLE_PYTHON", "")
ORACLE_SOURCE = os.environ.get("KERYKEION_ORACLE_SOURCE", "")
SOURCE_SHA = "cf0526dccde5d382f764ac73dec0e12a3af4aca13c4b52d7fb14abd20e39f4e2"
DATA = Path(os.environ.get("KERYKEION_LEB_FILE", Path.home() / ".libephemeris/leb/base_core.leb2"))
CASES = [(jd, body, flags, False, False)
         for jd in (2451545.0, 2460111.0208333335)
         for body in range(10) for flags in (2, 258, 18, 10, 66, 514, 1026)]
CASES += [(2451545.0, body, 2, False, False) for body in (10, 11, 12, 13, 14, -1, 21, 22, 999999)]
CASES += [(2451545.0, body, 2, True, False) for body in (15, 16, 17, 18, 19, 20, 10001)]
CASES += [(2451545.0, body, flags, False, False)
          for body in (0, 1, 4) for flags in (2 | 65536, 2 | 2048, 2 | 4096, 2 | 8192, 2 | 16384)]
CASES += [(2451545.0, body, 32770, False, True) for body in (0, 1, 4)]
DRIVER = """
import hashlib,json,sys
from pathlib import Path
source=Path(sys.argv[1]).resolve()
assert hashlib.sha256((source/'kerykeion/ephemeris_backend/backend.py').read_bytes()).hexdigest()==sys.argv[2]
sys.path.insert(0,str(source))
from kerykeion.ephemeris_backend.backend import ephe,BACKEND_NAME,ephemeris_session
import libephemeris
assert BACKEND_NAME=='libephemeris' and libephemeris.__version__=='3.2.1'
libephemeris.set_precision_tier('base')
results=[]
for jd,body,flags,grouped,top in json.loads(sys.argv[3]):
    try:
        if top:
            with ephemeris_session(perspective_type='Topocentric',topo=(12.5,41.9,100)):
                value=ephe.pheno_ut(jd,body,flags)
        else: value=ephe.pheno_ut(jd,body,flags)
        results.append({'value':value})
    except Exception as error: results.append({'error':type(error).__name__})
print(json.dumps(results))
"""


@unittest.skipUnless(
    ORACLE_PYTHON and Path(ORACLE_PYTHON).is_file()
    and ORACLE_SOURCE and (Path(ORACLE_SOURCE) / "kerykeion/ephemeris_backend/backend.py").is_file()
    and all((DATA.parent / f"base_{group}.leb2").is_file()
            for group in ("core", "asteroids", "exotics", "apogee")),
    "requires immutable oracle and existing explicit Base groups",
)
class OraclePhenoUtTests(unittest.TestCase):
    def tearDown(self):
        backend.ephe.select_analytical()

    def test_every_native_word_at_unchanged_strict_budget(self):
        env = {key: value for key, value in os.environ.items() if not key.startswith("KERYKEION_")}
        env["PYTHONDONTWRITEBYTECODE"] = "1"
        env["LIBEPHEMERIS_PRECISION"] = "base"
        proc = subprocess.run(
            [ORACLE_PYTHON, "-B", "-c", DRIVER, ORACLE_SOURCE, SOURCE_SHA, json.dumps(CASES)],
            cwd="/tmp", env=env, capture_output=True, text=True, timeout=120,
        )
        self.assertEqual(proc.returncode, 0, "raw phenomena source oracle execution failed")
        expected = json.loads(proc.stdout)
        self.assertEqual(len(expected), len(CASES))
        selected = None
        maximum = 0.0
        misses = []
        errors = []
        numeric = failures = words = 0
        for index, (case, source) in enumerate(zip(CASES, expected)):
            jd, body, flags, grouped, top = case
            if selected is not grouped:
                if grouped: backend.ephe.select_leb_directory(DATA.parent, "base")
                else: backend.ephe.select_leb(str(DATA))
                selected = grouped
            try:
                if top:
                    with backend.ephemeris_session(perspective_type="Topocentric", topo=(12.5, 41.9, 100)):
                        actual = backend.ephe.pheno_ut(jd, body, flags)
                else: actual = backend.ephe.pheno_ut(jd, body, flags)
            except _native.NativeCalculationError:
                if "error" in source: failures += 1
                else: errors.append(index)
                continue
            if "error" in source:
                errors.append(index)
                continue
            numeric += 1
            self.assertIs(type(actual), tuple)
            self.assertEqual(len(actual), 20)
            self.assertEqual(len(source["value"]), 20)
            for slot, (word, reference) in enumerate(zip(actual, source["value"])):
                words += 1
                self.assertIs(type(word), float)
                if math.isnan(word) and math.isnan(reference): continue
                if not math.isfinite(word) or not math.isfinite(reference):
                    if word != reference: misses.append((index, slot))
                    continue
                delta = abs(word - reference)
                maximum = max(maximum, delta)
                if delta > 1e-9: misses.append((index, slot))
        print(f"pheno_ut LEB source: cases={len(CASES)} numeric={numeric} words={words} "
              f"error_matches={failures} shape_misses={len(errors)} word_misses={len(misses)} "
              f"maximum_delta={maximum:.6e}")
        if misses:
            print("numeric failing inputs/slots:", [(CASES[index], slot) for index, slot in misses])
        self.assertEqual(errors, [], "source/native outcome differs at input indices")
        self.assertEqual(misses, [], "unchanged strict1e-9-unit gate failed at input/slot indices")


if __name__ == "__main__":
    unittest.main()
