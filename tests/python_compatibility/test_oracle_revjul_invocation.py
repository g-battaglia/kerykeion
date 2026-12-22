"""Selected revjul invocation; reference values remain subprocess RAM."""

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
    ([JD], {}),
    ([], {"jd": JD}),
    ([], {}),
    ([], {"bad": JD}),
    ([JD, 1, 0], {}),
    ([JD], {"jd": JD}),
    ([JD], {"bad": 1}),
    ([], {"jd": JD, "bad": 1}),
    ([JD], {"cal": 0}),
    ([JD], {"gregflag": 0}),
    ([None], {}),
    (["not-a-day"], {}),
    (["2451545.0"], {}),
    ([JD, None], {}),
    ([JD, 7], {}),
    ([JD, "1"], {}),
    ([2460111.0208333335], {}),
    ([1520422.0, 0], {}),
    ([1721426.0, 1], {}),
    # Exact neighbours of midnight in the admitted C domain. The Swiss
    # inverse retains binary64 hour words that the application inverse drops.
    ([float.fromhex("-0x1.fffffffffffffp-2"), 0], {}),
    ([float.fromhex("-0x1.fffffffffffffp-2"), 1], {}),
    ([float.fromhex("0x1.0000000000001p-1"), 0], {}),
    ([float.fromhex("0x1.0000000000001p-1"), 1], {}),
    ([float.fromhex("0x1.0000000000003p-1"), 0], {}),
    ([float.fromhex("0x1.0000000000003p-1"), 1], {}),
    ([], {"jd": JD, "cal": 1, "bad": 1}),
]


WORKER = DRIVER + """
results = []
for args, kwargs in json.loads(sys.argv[2]):
    try:
        result = ephe.revjul(*args, **kwargs)
        results.append({
            "value": result,
            "type": type(result).__name__,
            "component_types": [type(item).__name__ for item in result],
        })
    except Exception as error:
        results.append({"error": qualified_exception_class(type(error))})
print(json.dumps(results))
"""


class OracleRevjulInvocationTests(unittest.TestCase):
    def compare_cases(self, label, cases, engine):
        """Compare ephemeral day values/types/errors; keep only input/count/scalar evidence."""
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
        values = errors = nulls = 0
        for index, ((args, kwargs), reference) in enumerate(zip(cases, expected)):
            try:
                result = backend.ephe.revjul(*args, **kwargs)
                actual = {
                    "value": list(result),
                    "type": type(result).__name__,
                    "component_types": [type(item).__name__ for item in result],
                }
            except Exception as error:
                actual = {"error": qualified_exception_class(type(error))}
            if "error" in reference:
                errors += 1
            else:
                values += 1
                nulls += reference["value"] is None
            matches = actual == reference
            if "value" in actual and "value" in reference:
                matches = (
                    actual["type"] == reference["type"]
                    and actual["component_types"] == reference["component_types"]
                )
                if matches and reference["type"] == "tuple":
                    matches = (
                        actual["value"][:3] == reference["value"][:3]
                        and actual["value"][3].hex() == reference["value"][3].hex()
                    )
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
            f"revjul {engine} {label}: cases={len(cases)} values={values} nulls={nulls} errors={errors} mismatches={len(misses)}"
        )
        self.assertEqual(misses, [], "complete selected revjul invocation gate failed")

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
