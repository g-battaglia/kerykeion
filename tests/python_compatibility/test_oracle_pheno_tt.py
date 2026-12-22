"""Direct TT full phenomena parity; reference arrays remain subprocess-memory only."""

import importlib.abc
import inspect
import json
import math
import os
from pathlib import Path
import subprocess
import sys
import unittest
import warnings


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from failures import qualified_exception_class  # noqa: E402
from kerykeion.ephemeris_backend import backend  # noqa: E402

ORACLE_PYTHON = os.environ.get("KERYKEION_ORACLE_PYTHON", "")
ORACLE_SOURCE = os.environ.get("KERYKEION_ORACLE_SOURCE", "")
SOURCE_SHA = "cf0526dccde5d382f764ac73dec0e12a3af4aca13c4b52d7fb14abd20e39f4e2"
DATA = Path(os.environ.get("KERYKEION_LEB_FILE", Path.home() / ".libephemeris/leb/base_core.leb2"))
CASES = [(jd, body, flags, False, False)
         for jd in (2451545.0, 2460111.0208333335)
         for body in (0, 1, 2, 3, 4) for flags in (2, 18)]
CASES += [(2451545.0, body, flags, False, False)
          for body in (0, 1) for flags in (66, 65538, 2050, 4098, 8194, 16386)]
CASES += [(2451545.0, body, 32770, False, True) for body in (0, 1, 3)]
CASES += [(2451545.0, body, 2, True, False) for body in (15, 17, 10001)]
CASES += [(2451545.0, body, 2, False, False) for body in (10, 11, 21, 22, 14, -1, 999999)]
CASES += [(None, body, None, False, False) for body in (14, -1)]
CASES += [(None, 0, 2, False, False), (2451545.0, 0, None, False, False),
          (2451545.0, 0, 32770, False, False)]
# Optional scoped rerun of repaired protocol inputs; the default remains complete.
_selected = os.environ.get('KERYKEION_PHENO_TT_CASE_INDICES', '')
if _selected:
    CASES = [CASES[int(index)] for index in _selected.split(',')]
DRIVER = inspect.getsource(qualified_exception_class) + "\n" + """
import hashlib,json,sys,warnings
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
    with warnings.catch_warnings(record=True) as caught:
        warnings.simplefilter("always")
        try:
            if top:
                with ephemeris_session(perspective_type='Topocentric',topo=(12.5,41.9,100)):
                    value=ephe.pheno(jd,body,flags)
            else: value=ephe.pheno(jd,body,flags)
            results.append({'value':value})
        except Exception as error: results.append({'error': qualified_exception_class(type(error))})
    results[-1]["warnings"]=[(w.category.__name__,str(w.message)) for w in caught]
print(json.dumps(results))
"""


@unittest.skipUnless(
    backend.BACKEND_NAME == "libephemeris"
    and ORACLE_PYTHON and Path(ORACLE_PYTHON).is_file()
    and ORACLE_SOURCE and (Path(ORACLE_SOURCE) / "kerykeion/ephemeris_backend/backend.py").is_file()
    and all((DATA.parent / f"base_{group}.leb2").is_file()
            for group in ("core", "asteroids", "exotics", "apogee")),
    "requires immutable oracle and existing explicit Base groups",
)
class OraclePhenoTtTests(unittest.TestCase):
    def tearDown(self):
        backend.ephe.reopen()

    def test_every_native_word_at_unchanged_strict_budget(self):
        env = {key: value for key, value in os.environ.items() if not key.startswith("KERYKEION_")}
        env["PYTHONDONTWRITEBYTECODE"] = "1"
        env["KERYKEION_BACKEND"] = "libephemeris"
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
        error_details = []
        numeric = failures = words = 0
        warning_misses = []
        warning_count = 0
        for index, (case, source) in enumerate(zip(CASES, expected)):
            jd, body, flags, grouped, top = case
            if selected is not grouped:
                if grouped: backend.ephe.select_leb_directory(DATA.parent, "base")
                else: backend.ephe.select_leb(str(DATA))
                selected = grouped
            caught = []
            try:
                with warnings.catch_warnings(record=True) as caught:
                    warnings.simplefilter("always")
                    if top:
                        with backend.ephemeris_session(perspective_type="Topocentric", topo=(12.5, 41.9, 100)):
                            actual = backend.ephe.pheno(jd, body, flags)
                    else: actual = backend.ephe.pheno(jd, body, flags)
            except Exception as error:
                native_warnings = [[w.category.__name__, str(w.message)] for w in caught]
                warning_count += len(native_warnings)
                if native_warnings != source.get('warnings', []): warning_misses.append(case)
                detail = qualified_exception_class(type(error))
                if detail == source.get('error'): failures += 1
                else:
                    errors.append(index)
                    error_details.append({'input':case, 'actual':detail, 'expected':source.get('error')})
                continue
            native_warnings = [[w.category.__name__, str(w.message)] for w in caught]
            warning_count += len(native_warnings)
            if native_warnings != source.get('warnings', []): warning_misses.append(case)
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
        print(f"pheno TT LEB source: cases={len(CASES)} numeric={numeric} words={words} "
              f"error_matches={failures} shape_misses={len(errors)} word_misses={len(misses)} "
              f"maximum_delta={maximum:.6e} warnings={warning_count} warning_misses={len(warning_misses)}")
        if error_details: print("error discrepancies:", json.dumps(error_details))
        if misses:
            print("numeric failing inputs/slots:", [(CASES[index], slot) for index, slot in misses])
        self.assertEqual(warning_misses, [], "complete warning protocol differs")
        self.assertEqual(errors, [], "source/native outcome differs at input indices")
        self.assertEqual(misses, [], "unchanged strict1e-9-unit gate failed at input/slot indices")


if __name__ == "__main__":
    unittest.main()
