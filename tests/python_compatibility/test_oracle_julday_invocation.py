"""Selected julday invocation; reference values remain subprocess RAM."""

import json
import math
import os
from pathlib import Path
import subprocess
import sys
import unittest


sys.path.insert(0, str(Path(__file__).resolve().parent))
from failures import qualified_exception_class
from utc_sdk_support import DRIVER, ENGINE, LIB_PYTHON, SOURCE, SWISS_PYTHON, backend, sdk_digest

LIB_DIGEST = sdk_digest("libephemeris")
SWISS_DIGEST = sdk_digest("swisseph")
INVOCATIONS = [
    ([2000, 1, 1], {}),
    ([], {"year": 2000, "month": 1, "day": 1}),
    ([], {}),
    ([2000], {}),
    ([2000, 1], {}),
    ([2000, 1, 1, 12, 1, 0], {}),
    ([], {"bad": 2000}),
    ([2000, 1, 1], {"year": 2000}),
    ([2000, 1, 1], {"bad": 1}),
    ([], {"year": 2000, "month": 1, "day": 1, "bad": 1}),
    ([], {"year": 2000, "month": 1, "day": 1, "hour": 0, "cal": 0}),
    ([], {"year": 2000, "month": 1, "day": 1, "hour": 0, "gregflag": 0}),
    ([2000, 1, 1], {"hour": 0}),
    ([2000, 1, 1], {"cal": 0}),
    ([2000, 1, 1], {"gregflag": 0}),
    ([None, 1, 1], {}),
    (["2000", 1, 1], {}),
    ([None, 6, 1], {}),
    ([2000, None, 1], {}),
    ([2000, "1", 1], {}),
    ([2000, 1, None], {}),
    ([2000, 1, "1"], {}),
    ([2000, 1, 1, None], {}),
    ([2000, 1, 1, "12"], {}),
    ([2000, 1, 1, 12, None], {}),
    ([2000, 1, 1, 12, 7], {}),
    ([2000, 1, 1, 12, "1"], {}),
    ([-550, 10, 7, 12, 0], {}),
    ([0, 1, 1, 12, 1], {}),
    ([2023, 2, 29, 14.5, 1], {}),
    ([2000.5, 1, 1], {}),
    ([2000, 1.5, 1], {}),
    ([2000, 1, 1.5], {}),
    ([2000, 0, 1], {}),
    ([2000, 13, 1], {}),
    ([2000, 1, -1], {}),
    ([2000, 1, 256], {}),
    ([-4855, 4, 21, 29.595843167001938, 1], {}),
    ([-1843, 12, 20, 35.66237527131544, 0], {}),
]


WORKER = DRIVER + """
results = []
for args, kwargs in json.loads(sys.argv[2]):
    try:
        result = ephe.julday(*args, **kwargs)
        results.append({"value": result, "type": type(result).__name__})
    except Exception as error:
        results.append({"error": qualified_exception_class(type(error))})
print(json.dumps(results))
"""


class OracleJuldayInvocationTests(unittest.TestCase):
    def compare_cases(self, label, cases, engine):
        """Compare ephemeral Julian-day values/types/errors; keep only input/count/scalar evidence."""
        env = {k: v for k, v in os.environ.items() if not k.startswith("KERYKEION_")}
        env.update(KERYKEION_BACKEND=engine, PYTHONDONTWRITEBYTECODE="1")
        python = LIB_PYTHON if engine == "libephemeris" else SWISS_PYTHON
        source = subprocess.run(
            [
                python,
                "-B",
                "-c",
                WORKER,
                SOURCE,
                json.dumps(cases),
                engine,
                sdk_digest(engine),
            ],
            capture_output=True,
            text=True,
            env=env,
            cwd="/tmp",
            timeout=90,
        )
        self.assertEqual(source.returncode, 0, source.stderr)
        expected = json.loads(source.stdout)
        self.assertEqual(len(expected), len(cases))
        misses = []
        values = errors = nulls = undefined = 0
        maximum = 0.0
        for index, ((args, kwargs), reference) in enumerate(zip(cases, expected)):
            try:
                result = backend.ephe.julday(*args, **kwargs)
                actual = {"value": result, "type": type(result).__name__}
            except Exception as error:
                actual = {"error": qualified_exception_class(type(error))}
            if "error" in reference:
                errors += 1
            else:
                values += 1
                nulls += reference["value"] is None
                undefined += reference["type"] == "float" and math.isnan(
                    reference["value"]
                )
            matches = actual == reference
            if "value" in actual and "value" in reference:
                matches = actual["type"] == reference["type"]
                if matches and reference["type"] == "float":
                    delta = abs(actual["value"] - reference["value"])
                    maximum = max(maximum, delta)
                    matches = actual["value"].hex() == reference["value"].hex()
            if not matches:
                misses.append(index)
                print(
                    "failing input:",
                    label,
                    index,
                    args,
                    kwargs,
                    actual.get("error"),
                    reference.get("error"),
                )
        print(
            f"julday {engine} {label}: cases={len(cases)} values={values} nulls={nulls} undefined={undefined} errors={errors} mismatches={len(misses)} max_days={maximum:.6e}"
        )
        self.assertEqual(misses, [], "complete selected julday invocation gate failed")

    @unittest.skipUnless(
        ENGINE == "swisseph" and SOURCE and Path(SOURCE).is_dir() and SWISS_PYTHON and SWISS_DIGEST,
        "requires immutable Swiss source oracle",
    )
    def test_selected_swiss_invocation(self):
        self.compare_cases("invocation", INVOCATIONS, "swisseph")

    @unittest.skipUnless(
        ENGINE == "libephemeris" and LIB_PYTHON and LIB_DIGEST,
        "requires pinned LibEphemeris SDK oracle",
    )
    def test_pinned_lib_invocation(self):
        self.compare_cases("invocation", INVOCATIONS, "libephemeris")


if __name__ == "__main__":
    unittest.main()
