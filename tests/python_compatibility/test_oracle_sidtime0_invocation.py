"""Selected sidtime0 invocation; reference values remain subprocess RAM."""

import json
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
JD = 2451545.0
INVOCATIONS = [
    ([2451545.0, 23.44, 0.0], {}),
    ([], {"jd": 2451545.0, "obliquity": 23.44, "nutation": 0.0}),
    ([], {"tjdut": 2451545.0, "eps": 23.44, "nut": 0.0}),
    ([], {}),
    ([2451545.0], {}),
    ([2451545.0, 23.44], {}),
    ([2451545.0, 23.44, 0, 1], {}),
    ([], {"bad": 2451545.0}),
    ([2451545.0, 23.44, 0], {"jd": 2451545.0}),
    ([2451545.0, 23.44, 0], {"nut": 0}),
    ([], {"jd": 2451545.0, "obliquity": 23.44, "bad": 0}),
    ([], {"tjdut": 2451545.0, "eps": 23.44, "bad": 0}),
    ([None, 23.44, 0], {}),
    (["not-a-day", 23.44, 0], {}),
    (["2451545.0", 23.44, 0], {}),
    ([2451545.0, None, 0], {}),
    ([2451545.0, "bad", 0], {}),
    ([2451545.0, 23.44, None], {}),
    ([2451545.0, 23.44, "bad"], {}),
    ([2460111.0208333335, 23.4, -0.005], {}),
    ([2451545.0, 23.44], {"nutation": 0}),
    ([2451545.0, 23.44], {"nut": 0}),
    ([], {"tjdut": 2451545.0, "eps": 23.44, "nutation": 0.0}),
]


WORKER = DRIVER + """
result_rows = []
invoke = getattr(ephe, sys.argv[5])
for args, kwargs in json.loads(sys.argv[2]):
    try:
        value = invoke(*args, **kwargs)
        result_rows.append({"value": value, "type": type(value).__name__})
    except Exception as error:
        result_rows.append({"error": qualified_exception_class(type(error))})
print(json.dumps(result_rows))
"""


class OracleSidtime0InvocationTests(unittest.TestCase):
    def compare_cases(self, label, cases, engine="swisseph", name="sidtime0"):
        """Compare ephemeral hour values/types/errors; keep only input/count/scalar evidence."""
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
                name,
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
        values = errors = nulls = 0
        maximum = 0.0
        for index, ((args, kwargs), reference) in enumerate(zip(cases, expected)):
            try:
                result = getattr(backend.ephe, name)(*args, **kwargs)
                actual = {"value": result, "type": type(result).__name__}
            except Exception as error:
                actual = {"error": qualified_exception_class(type(error))}
            if "error" in reference:
                errors += 1
            else:
                values += 1
                nulls += reference["value"] is None
            matches = actual == reference
            if "value" in actual and "value" in reference:
                matches = actual["type"] == reference["type"]
                if matches and reference["type"] == "float":
                    delta = abs(actual["value"] - reference["value"])
                    maximum = max(maximum, delta)
                    matches = delta * 15.0 <= 1e-9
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
            f"{name} {engine} {label}: cases={len(cases)} values={values} nulls={nulls} errors={errors} mismatches={len(misses)} max_hours={maximum:.6e}"
        )
        self.assertEqual(
            misses, [], "complete selected sidtime0 invocation gate failed"
        )

    @unittest.skipUnless(
        ENGINE == "swisseph" and SOURCE and SWISS_PYTHON and SWISS_DIGEST,
        "requires admitted Swiss source",
    )
    def test_selected_swiss_invocation(self):
        incomplete_scalar_calls = [([None], {}), ([JD, None], {})]
        self.compare_cases("invocation", [*INVOCATIONS, *incomplete_scalar_calls])

    @unittest.skipUnless(
        ENGINE == "libephemeris" and LIB_PYTHON and LIB_DIGEST, "requires admitted Lib SDK"
    )
    def test_pinned_lib_invocation(self):
        self.compare_cases("invocation", INVOCATIONS, "libephemeris")


if __name__ == "__main__":
    unittest.main()
