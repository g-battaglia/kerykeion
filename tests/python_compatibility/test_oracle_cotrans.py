"""Finite coordinate rotation parity; reference triples remain only in memory."""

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
from compatibility_paths import LEB_FILE as DATA, select_real_backend, sdk_backend_source_digest

ORACLE_PYTHON = os.environ.get("KERYKEION_ORACLE_PYTHON", "")
SWISS_PYTHON = os.environ.get("KERYKEION_SWISS_ORACLE_PYTHON", "")
ORACLE_SOURCE = os.environ.get("KERYKEION_ORACLE_SOURCE", "")
CASES = [
    (coord, eps)
    for coord in (
        (45.0, 10.0, 1.0),
        (90.0, 0.0, 1),
        (0.0, 0.0, 0),
        (180.0, -20.0, -2.0),
        (270.0, 90.0, 3.0),
        (360.0, 0.0, 1.0),
        (359.999, -89.9, 1.0),
        (-10.0, 120.0, 1.0),
    )
    for eps in (0.0, 23.44, -23.44)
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
print(json.dumps([ephe.cotrans(coord,eps) for coord,eps in json.loads(sys.argv[3])]))
"""


@unittest.skipUnless(
    ORACLE_SOURCE
    and (Path(ORACLE_SOURCE) / "kerykeion/ephemeris_backend/backend.py").is_file(),
    "requires immutable source oracle",
)
class OracleCotransTests(unittest.TestCase):
    def tearDown(self):
        backend.ephe.reopen()

    def compare_engine(self, engine, python, label):
        """Compare every original input with its actual selected source engine."""
        env = {
            key: value
            for key, value in os.environ.items()
            if not key.startswith("KERYKEION_")
        }
        env.update(PYTHONDONTWRITEBYTECODE="1", KERYKEION_BACKEND=label)
        proc = subprocess.run(
            [
                python,
                "-B",
                "-c",
                DRIVER,
                ORACLE_SOURCE,
                sdk_backend_source_digest(ORACLE_SOURCE),
                json.dumps(CASES),
                label,
            ],
            cwd="/tmp",
            env=env,
            capture_output=True,
            text=True,
            timeout=120,
        )
        self.assertEqual(
            proc.returncode,
            0,
            "coordinate rotation selected source oracle execution failed",
        )
        expected = json.loads(proc.stdout)
        self.assertEqual(len(expected), len(CASES))
        select_real_backend(backend.ephe)
        self.assertEqual(backend.ephe.selected_backend, "leb" if engine == "leb" else "swiss")
        maximum = 0.0
        for index, ((coord, eps), source) in enumerate(zip(CASES, expected)):
            actual = backend.ephe.cotrans(coord, eps)
            self.assertIs(type(actual), tuple)
            self.assertEqual(len(actual), 3)
            self.assertEqual(actual[2], source[2], f"case {index}/{engine}: distance")
            self.assertIs(type(actual[2]), type(source[2]))
            for value, target in zip(actual[:2], source[:2]):
                delta = abs(value - target)
                maximum = max(maximum, delta)
                self.assertTrue(
                    delta <= 1e-9,
                    f"case {index}/{engine}: rotation misses unchanged 1e-9 degree gate",
                )
        print(
            f"cotrans selected {label} oracle: {len(CASES)} cases; max_degrees={maximum:.6e}"
        )

    @unittest.skipUnless(
        ORACLE_PYTHON and Path(ORACLE_PYTHON).is_file() and DATA.is_file(),
        "requires immutable oracle and explicit existing Base LEB image",
    )
    def test_original_leb_sign_seam_domain_and_distance(self):
        self.compare_engine("leb", ORACLE_PYTHON, "libephemeris")

    @unittest.skipUnless(
        SWISS_PYTHON and Path(SWISS_PYTHON).is_file(),
        "requires actual immutable Swiss source runtime",
    )
    def test_actual_swiss_sign_seam_domain_and_distance(self):
        self.compare_engine("analytical", SWISS_PYTHON, "swisseph")


if __name__ == "__main__":
    unittest.main()
