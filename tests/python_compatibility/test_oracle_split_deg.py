"""Compare split_deg against the admitted native SDK without retaining reference tuples."""
import inspect
import json
import math
import os
import subprocess
import unittest
from pathlib import Path

import utc_sdk_support as sdk
from compatibility_paths import real_backend, select_real_backend
from failures import assert_same_failure, expect_public_failure
from kerykeion import _native
from kerykeion.ephemeris_backend import backend

DEGREES=(-450.25,-360.0,-30.5,-0.0,0.0,1e-14,12.5,40.0/3,math.nextafter(30.0,0.0),30.0,math.nextafter(30.0,math.inf),45.5,359.9999,360.0,390.0,450.25,720.0,1000.25)
FLAGS=(0,1,2,4,7,8,9,12,20,36,28,60,1024,1025,1028,1040,1056,1032,-1)
CASES=[(degree,flag) for degree in DEGREES for flag in FLAGS]
CASES += [(kind,0) for kind in ('none','text','complex','decimal','fraction','nan','inf','negative_inf')]
CASES += [(45.5,flag) for flag in ('none','float','huge','negative_huge',1<<40,-(1<<40))]
CASES += [(1e20,flag) for flag in (0,8,1024)]
CASES += [(True,False),('none','none'),('decimal',1024)]

def decode(value):
    """Resolve input-only scalar descriptors; no result or arithmetic is built."""
    from decimal import Decimal
    from fractions import Fraction
    if not isinstance(value, str):
        return value
    return {'none':None,'text':'45.5','complex':1+2j,'decimal':Decimal('45.5'),
            'fraction':Fraction(91,2),'nan':float('nan'),'inf':float('inf'),
            'negative_inf':-float('inf'),'float':8.0,'huge':(1<<80)|8,
            'negative_huge':-(1<<80)|8}[value]

DRIVER = sdk.DRIVER + inspect.getsource(decode) + """
module = _core if sys.argv[3] == 'libephemeris' else swisseph
assert Path(module.__file__).resolve(strict=True).is_relative_to(Path(sys.prefix).resolve())
results = []
for degree, flag in json.loads(sys.argv[2]):
    try:
        results.append({'value': ephe.split_deg(decode(degree), decode(flag))})
    except Exception as error:
        results.append({'error': qualified_exception_class(type(error))})
print(json.dumps(results))
"""

def outside_swiss_domain(degree):
    """The native C worker must never receive an undefined integer conversion."""
    return degree in ("nan", "inf", "negative_inf") or degree == 1e20


class OracleSplitDegTests(unittest.TestCase):
    def tearDown(self):
        backend.ephe.reopen()

    def test_complete_finite_matrix_at_unchanged_budget(self):
        engine = real_backend()
        python = sdk.LIB_PYTHON if engine == "libephemeris" else sdk.SWISS_PYTHON
        self.assertTrue(sdk.SOURCE and Path(sdk.SOURCE).is_dir() and python,
                        "requires the selected immutable source oracle")
        select_real_backend(backend.ephe)
        split = backend.ephe.split_deg

        # Every original input is checked. Only safe inputs go to the C oracle.
        cases = [case for case in CASES if engine != "swisseph"
                 or not outside_swiss_domain(case[0])]
        env = {key: value for key, value in os.environ.items()
               if not key.startswith("KERYKEION_")}
        env.update(KERYKEION_BACKEND=engine, PYTHONDONTWRITEBYTECODE="1")
        source = subprocess.run(
            [python, "-I", "-B", "-c", DRIVER, sdk.SOURCE, json.dumps(cases),
             engine, sdk.admitted_sdk_digest(engine)],
            capture_output=True, text=True, env=env, cwd="/tmp", timeout=90,
        )
        self.assertEqual(source.returncode, 0, "selected degree-split oracle failed")
        reference = json.loads(source.stdout)
        self.assertEqual(len(reference), len(cases))

        for index, ((degree, flag), expected) in enumerate(zip(cases, reference, strict=True)):
            with self.subTest(engine=engine, case=index):
                if "error" in expected:
                    assert_same_failure(lambda: split(decode(degree), decode(flag)), expected["error"])
                    continue
                actual = split(decode(degree), decode(flag))
                self.assertIs(type(actual), tuple)
                self.assertEqual(tuple(type(value) for value in actual),
                                 (int, int, int, float, int))
                target = expected["value"]
                self.assertEqual(len(target), 5)
                for slot in (0, 1, 2, 4):
                    self.assertTrue(actual[slot] == target[slot],
                                    f"selected SDK integer slot {slot} differs")
                if math.isnan(target[3]):
                    self.assertTrue(math.isnan(actual[3]))
                else:
                    self.assertTrue(abs(actual[3] - target[3]) <= 1e-9,
                                    "fraction differs at unchanged 1e-9 arcsecond gate")

        if engine == "swisseph":
            guarded = [(degree, flag) for degree, flag in CASES if outside_swiss_domain(degree)]
            self.assertEqual(len(guarded), 6)
            for degree, flag in guarded:
                with self.subTest(domain="unsafe C conversion", degree=degree, flag=flag):
                    with expect_public_failure(self, _native.NativeCalculationError):
                        split(decode(degree), flag)


if __name__ == "__main__":
    unittest.main()
