"""Selected Swiss mode-name metadata; reference strings remain subprocess RAM."""

import json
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
MODES = list(range(48)) + [
    48,
    49,
    255,
    256,
    512,
    65536,
    261,
    2**31 - 1,
    2**31,
    2**63,
    10**80,
    1.5,
    "1",
    None,
    True,
    False,
]
INVOCATIONS = [
    ([0], {}),
    ([], {"sidmode": 0}),
    ([], {}),
    ([], {"bad": 0}),
    ([0, 1], {}),
    ([None], {}),
    ([1.5], {}),
    ([0], {"sidmode": 1}),
    ([0], {"bad": 1}),
    ([], {"sidmode": 0, "bad": 1}),
    ([], {"x": 0}),
    ([0], {"x": 0}),
    ([], {"sidmode": None}),
    ([], {"sidmode": 2**31}),
    ([], {"sidmode": "1"}),
    ([], {"sidmode": 255}),
]
LEB_MODES = list(range(47)) + [47, 48, 255, -1, 256, 257, 2**80 + 1, -257]


WORKER = DRIVER + """
results = []
for args, kwargs in json.loads(sys.argv[2]):
    try:
        value = ephe.get_ayanamsa_name(*args, **kwargs)
        results.append({"value": value, "type": type(value).__name__})
    except Exception as error:
        results.append({"error": qualified_exception_class(type(error))})
print(json.dumps(results))
"""


@unittest.skipUnless(
    SOURCE and Path(SOURCE).is_dir(),
    "requires the selected pinned reference",
)
class OracleSwissAyanamsaNameTests(unittest.TestCase):
    def setUp(self):
        if backend.BACKEND_NAME == "swisseph":
            backend.ephe.select_analytical()

    def tearDown(self):
        if backend.BACKEND_NAME == "swisseph":
            backend.ephe.select_analytical()
        else:
            backend.ephe.reopen()

    def compare_cases(self, label, cases, engine="swisseph"):
        """Compare full ephemeral names/types/errors; print input/count/error evidence only."""
        env = {k: v for k, v in os.environ.items() if not k.startswith("KERYKEION_")}
        env.update(KERYKEION_BACKEND=engine, PYTHONDONTWRITEBYTECODE="1")
        python = LEB_PYTHON if engine == "libephemeris" else SWISS_PYTHON
        source = subprocess.run(
            [python, "-B", "-c", WORKER, SOURCE, json.dumps(cases), engine, sdk_digest(engine)],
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
                result = backend.ephe.get_ayanamsa_name(*args, **kwargs)
                actual = {"value": result, "type": type(result).__name__}
            except Exception as error:
                actual = {"error": qualified_exception_class(type(error))}
            if "error" in reference:
                errors += 1
            else:
                values += 1
                nulls += reference["value"] is None
            if actual != reference:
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
            f"get_ayanamsa_name {engine} {label}: cases={len(cases)} values={values} nulls={nulls} errors={errors} mismatches={len(misses)}"
        )
        self.assertEqual(misses, [], "complete selected metadata/error gate failed")

    @unittest.skipUnless(
        ENGINE == "swisseph" and SWISS_PYTHON and sdk_digest("swisseph"),
        "requires the pinned Swiss oracle",
    )
    def test_selected_scalar_metadata(self):
        self.compare_cases("scalar", [([v], {}) for v in MODES])

    @unittest.skipUnless(
        ENGINE == "swisseph" and SWISS_PYTHON and sdk_digest("swisseph"),
        "requires the pinned Swiss oracle",
    )
    def test_selected_invocation(self):
        self.compare_cases("invocation", INVOCATIONS)

    @unittest.skipUnless(
        ENGINE == "libephemeris" and LEB_PYTHON
        and sdk_digest("libephemeris") and DATA.is_file(), "requires the pinned native LibEphemeris oracle"
    )
    def test_original_leb_metadata_regression(self):
        backend.ephe.select_leb(str(DATA))
        self.compare_cases(
            "legacy-scalar", [([v], {}) for v in LEB_MODES], "libephemeris"
        )


if __name__ == "__main__":
    unittest.main()
