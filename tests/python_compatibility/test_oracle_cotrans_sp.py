"""Finite source coordinate/rate parity; reference vectors remain in memory."""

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
from kerykeion.ephemeris_backend import backend  # noqa: E402
from compatibility_paths import LEB_FILE as DATA, select_real_backend, sdk_backend_source_digest

ORACLE_PYTHON = os.environ.get("KERYKEION_ORACLE_PYTHON", "")
SWISS_PYTHON = os.environ.get("KERYKEION_SWISS_ORACLE_PYTHON", "")
ORACLE_SOURCE = os.environ.get("KERYKEION_ORACLE_SOURCE", "")
CASES = [
    (coord, eps)
    for coord in (
        (45, 10, 1, 1, 0.1, 0),
        (90, 0, 1, 1, -0.1, 0.2),
        (0, 0, 0, 0, 0, 0),
        (180, -20, -2, -1, 0.5, -0.2),
        (270, 90, 3, 0.1, 0.2, 0.3),
        (360, 0, 1, 1, 0.1, 0),
        (359.999, -89.9, 1, -0.1, 0.2, 0),
        (-10, 120, 1, 1, 0.1, 0),
        (45, 10, -0.0, 0, 0, -0.0),
        (90, 66.55, 2, 1, -0.1, 0.2),
        (-10, -120, 1, 1, 0.1, 0),
    )
    for eps in (0.0, 23.44, -23.44)
]
ERROR_CASES = [
    [[], 23.44],
    [[1, 2, 3], 23.44],
    [None, 23.44],
    [[1, 2, 3], [], 23.44],
    [[], "bad epsilon"],
    [[45, 10, "bad radius", 1, 0.1, 0], 23.44],
]
DRIVER = """
import hashlib,json,sys
from pathlib import Path
source=Path(sys.argv[1]).resolve()
assert hashlib.sha256((source/'kerykeion/ephemeris_backend/backend.py').read_bytes()).hexdigest()==sys.argv[2]
sys.path.insert(0,str(source))
from kerykeion.ephemeris_backend.backend import ephe,BACKEND_NAME
assert BACKEND_NAME==sys.argv[4]
if BACKEND_NAME=='libephemeris':
 import libephemeris
 assert libephemeris.__version__=='3.2.1'
else:
 import swisseph
 assert swisseph.version=='2.10.03'
cases,errors=json.loads(sys.argv[3])
def read(args):
 try:return {'value':ephe.cotrans_sp(*args)}
 except Exception as exc:return {'error':[type(exc).__name__,str(exc)]}
results=[]
for coord,eps in cases:
 results.append([read([coord,eps]),read([coord[:3],coord[3:],eps])])
failures=[read(args) for args in errors]
print(json.dumps([results,failures]))
"""


@unittest.skipUnless(
    ORACLE_SOURCE
    and (Path(ORACLE_SOURCE) / "kerykeion/ephemeris_backend/backend.py").is_file(),
    "requires immutable source oracle",
)
class OracleCotransSpTests(unittest.TestCase):
    def tearDown(self):
        backend.ephe.reopen()

    def compare_selected(self, engine, python):
        """Retain all original flat/split/error inputs against the selected source."""
        env = {
            key: value
            for key, value in os.environ.items()
            if not key.startswith("KERYKEION_")
        }
        env.update(PYTHONDONTWRITEBYTECODE="1", KERYKEION_BACKEND=engine)
        proc = subprocess.run(
            [
                python,
                "-B",
                "-c",
                DRIVER,
                ORACLE_SOURCE,
                sdk_backend_source_digest(ORACLE_SOURCE),
                json.dumps([CASES, ERROR_CASES]),
                engine,
            ],
            cwd="/tmp",
            env=env,
            capture_output=True,
            text=True,
            timeout=120,
        )
        self.assertEqual(
            proc.returncode, 0, "selected rate rotation source oracle execution failed"
        )
        expected, failures = json.loads(proc.stdout)
        self.assertEqual(len(expected), len(CASES))
        self.assertEqual(len(failures), len(ERROR_CASES))
        maximum_degrees = maximum_rates = 0.0
        numeric = errors = nan_words = 0
        select_real_backend(backend.ephe)
        self.assertEqual(backend.ephe.selected_backend, "leb" if engine == "libephemeris" else "swiss")

        def compare(args, reference, index):
            nonlocal maximum_degrees, maximum_rates, numeric, errors, nan_words
            try:
                value = backend.ephe.cotrans_sp(*args)
            except Exception as exc:
                self.assertEqual(
                    [type(exc).__name__, str(exc)],
                    reference.get("error"),
                    f"case {index}/{engine}: actual source error protocol",
                )
                errors += 1
                return
            self.assertIn(
                "value", reference, f"case {index}/{engine}: missing source failure"
            )
            target = reference["value"]
            self.assertIs(type(value), tuple)
            self.assertEqual(len(value), len(target))
            if len(value) == 2:
                self.assertEqual(tuple(type(part) for part in value), (tuple, tuple))
                self.assertEqual(tuple(len(part) for part in value), (3, 3))
                actual, target = value[0] + value[1], target[0] + target[1]
            else:
                actual = value
            self.assertEqual(len(actual), 6)
            self.assertTrue(all(type(word) is float for word in actual))
            for word in (2, 5):
                self.assertEqual(
                    actual[word].hex(),
                    float(target[word]).hex(),
                    f"case {index}/{engine}: radial word",
                )
            for word in (0, 1, 3, 4):
                if math.isnan(target[word]):
                    self.assertTrue(
                        math.isnan(actual[word]),
                        f"case {index}/{engine}/{word}: native undefined word",
                    )
                    nan_words += 1
                    continue
                delta = abs(actual[word] - target[word])
                if word < 2:
                    maximum_degrees = max(maximum_degrees, delta)
                else:
                    maximum_rates = max(maximum_rates, delta)
                self.assertTrue(
                    delta <= 1e-9,
                    f"case {index}/{engine}/{word}: unchanged 1e-9 gate failed",
                )
            numeric += 1

        for index, ((coord, eps), reference) in enumerate(zip(CASES, expected)):
            for form, args in enumerate(((coord, eps), (coord[:3], coord[3:], eps))):
                compare(args, reference[form], f"{index}/{form}")
        for index, (args, reference) in enumerate(zip(ERROR_CASES, failures)):
            compare(args, reference, f"error/{index}")
        self.assertEqual(numeric + errors, len(CASES) * 2 + len(ERROR_CASES))
        print(
            f"cotrans_sp actual {engine}: numeric={numeric} errors={errors} nan_words={nan_words} "
            f"max_degrees={maximum_degrees:.6e} max_degrees_per_day={maximum_rates:.6e}"
        )

    @unittest.skipUnless(
        ORACLE_PYTHON and Path(ORACLE_PYTHON).is_file() and DATA.is_file(),
        "requires immutable oracle and explicit existing Base LEB image",
    )
    def test_original_leb_both_forms_rates_radial_types_and_errors(self):
        self.compare_selected("libephemeris", ORACLE_PYTHON)

    @unittest.skipUnless(
        SWISS_PYTHON and Path(SWISS_PYTHON).is_file(),
        "requires actual Swiss source oracle",
    )
    def test_actual_swiss_both_forms_rates_radial_types_and_errors(self):
        self.compare_selected("swisseph", SWISS_PYTHON)


if __name__ == "__main__":
    unittest.main()
