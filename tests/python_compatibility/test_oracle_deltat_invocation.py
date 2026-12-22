"""Selected deltat invocation; reference values remain subprocess RAM."""

import json
import math
import os
from pathlib import Path
import subprocess
import sys
import unittest


sys.path.insert(0, str(Path(__file__).resolve().parent))
from failures import qualified_exception_class
from utc_sdk_support import DRIVER, ENGINE, SOURCE, SOURCE_PYTHON, SWISS_PYTHON, backend, sdk_digest

LEB_PYTHON = (os.environ.get("KERYKEION_LIB_ORACLE_PYTHON")
              or os.environ.get("KERYKEION_ORACLE_PYTHON") or SOURCE_PYTHON)
DATA = Path(os.environ.get("KERYKEION_LEB_FILE") or Path.home() / ".libephemeris/leb/base_core.leb2")
JD = 2451545.0
INVOCATIONS = [
    ([JD], {}),
    ([], {"tjdut": JD}),
    ([], {}),
    ([], {"bad": JD}),
    ([JD, JD], {}),
    ([None], {}),
    (["not-a-day"], {}),
    (["2451545.0"], {}),
    ([JD], {"tjdut": JD}),
    ([JD], {"bad": JD}),
    ([], {"tjdut": JD, "bad": JD}),
    ([], {"x": JD}),
    ([JD], {"x": JD}),
    ([], {"tjdut": None}),
    ([], {"tjdut": "not-a-day"}),
    ([], {"tjdut": "2451545.0"}),
    ([], {"tjdut": 2460111.0208333335}),
]


WORKER = DRIVER + """
if sys.argv[3] == "libephemeris":
    ephe.set_calc_mode("leb")
    ephe.set_network_policy("sealed")
    ephe.set_precision_tier("base")
    ephe.set_leb_file(sys.argv[5])
results = []
for args, kwargs in json.loads(sys.argv[2]):
    try:
        value = ephe.deltat(*args, **kwargs)
        results.append({"value": value, "type": type(value).__name__})
    except Exception as error:
        results.append({"error": qualified_exception_class(type(error))})
print(json.dumps(results))
"""


@unittest.skipUnless(
    SOURCE and Path(SOURCE).is_dir(),
    "requires the selected pinned reference",
)
class OracleDeltatInvocationTests(unittest.TestCase):
    def setUp(self):
        if backend.BACKEND_NAME == "swisseph":
            backend.ephe.select_analytical()

    def tearDown(self):
        if backend.BACKEND_NAME == "swisseph":
            backend.ephe.select_analytical()
        else:
            backend.ephe.reopen()

    def compare_cases(self, label, cases, engine="swisseph"):
        """Compare ephemeral day values/types/errors; keep only input/count/scalar evidence."""
        env = {k: v for k, v in os.environ.items() if not k.startswith("KERYKEION_")}
        env.update(KERYKEION_BACKEND=engine, PYTHONDONTWRITEBYTECODE="1")
        python = LEB_PYTHON if engine == "libephemeris" else SWISS_PYTHON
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
                str(DATA),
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
                result = backend.ephe.deltat(*args, **kwargs)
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
                    if engine == "libephemeris":
                        matches = actual["value"].hex() == reference["value"].hex()
                    else:
                        matches = delta <= 1e-9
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
            f"deltat {engine} {label}: cases={len(cases)} values={values} nulls={nulls} undefined={undefined} errors={errors} mismatches={len(misses)} max_days={maximum:.6e}"
        )
        self.assertEqual(misses, [], "complete selected deltat invocation gate failed")

    @unittest.skipUnless(
        ENGINE == "swisseph" and SWISS_PYTHON and sdk_digest("swisseph"),
        "requires the pinned Swiss oracle",
    )
    def test_selected_swiss_invocation(self):
        self.compare_cases("invocation", INVOCATIONS)

    @unittest.skipUnless(
        ENGINE == "libephemeris" and LEB_PYTHON
        and sdk_digest("libephemeris") and DATA.is_file(), "requires the pinned native LibEphemeris oracle"
    )
    def test_original_leb_invocation(self):
        backend.ephe.select_leb(str(DATA))
        self.compare_cases("invocation", INVOCATIONS, "libephemeris")


if __name__ == "__main__":
    unittest.main()
