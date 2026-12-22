"""Complete finite Saros invocation gate; catalog integers remain in RAM."""

import json
import os
import subprocess
import unittest
import warnings

import utc_sdk_support as sdk

backend = sdk.backend

DAY = 2451545.0
CASES = [
    ([], {}), ([], {'bad': 0}), ([DAY], {'jd_eclipse': DAY}),
    ([DAY, 'solar', 0], {}), ([DAY], {'bad': 0}),
    ([], {'eclipse_type': 'solar'}), ([], {'jd_eclipse': DAY}),
    ([DAY], {}), ([DAY], {'eclipse_type': 'lunar'}),
    ([DAY, 'solar'], {'eclipse_type': 'lunar'}),
    ([DAY, 'solar'], {'bad': 0}),
    ([DAY, 'solar', 0], {'jd_eclipse': DAY}),
    ([], {'bad': 0, 'jd_eclipse': None}),
    ([], {'jd_eclipse': None, 'bad': 0}),
    ([], {'jd': DAY}), ([], {'jd_eclipse': DAY, 'eclipse_typ': 'solar'}),
    ([None], {}), ([DAY, None], {}), ([DAY, 'unknown'], {}),
    (['date'], {}), ([[]], {}),
    ([{'kind': 'nan'}], {}), ([{'kind': 'inf'}], {}),
]

DECODE = """
def decode(value):
    return float(value["kind"]) if isinstance(value, dict) else value
"""
_PROTOCOL = {}
exec(DECODE, _PROTOCOL)
decode = _PROTOCOL["decode"]

SDK_DRIVER = sdk.DRIVER + DECODE + """
results=[]
for args,kwargs in json.loads(sys.argv[2]):
 with warnings.catch_warnings(record=True) as emitted:
  warnings.simplefilter('always')
  try:
   value=ephe.get_saros_number(*[decode(x) for x in args],**{k:decode(v) for k,v in kwargs.items()})
   out={'value':value,'type':type(value).__name__}
  except BaseException as error:out={'error':qualified_exception_class(type(error))}
  out['warnings']=[[w.category.__name__,str(w.message)] for w in emitted]
  results.append(out)
print(json.dumps(results))
"""


class OracleSarosInvocationTests(unittest.TestCase):
    def compare_cases(self, engine, python):
        env = {key: value for key, value in os.environ.items() if not key.startswith("KERYKEION_")}
        env.update(KERYKEION_BACKEND=engine, PYTHONDONTWRITEBYTECODE="1")
        run = subprocess.run(
            [python, "-B", "-c", SDK_DRIVER, sdk.SOURCE, json.dumps(CASES), engine, sdk.SDK_DIGEST],
            cwd="/tmp", env=env, capture_output=True, text=True, timeout=90,
        )
        self.assertEqual(run.returncode, 0, run.stderr)
        expected = json.loads(run.stdout)
        for index, ((args, kwargs), wanted) in enumerate(zip(CASES, expected, strict=True)):
            with self.subTest(index=index), warnings.catch_warnings(record=True) as emitted:
                warnings.simplefilter("always")
                try:
                    value = backend.ephe.get_saros_number(
                        *[decode(value) for value in args],
                        **{key: decode(value) for key, value in kwargs.items()},
                    )
                    actual = {"value": value, "type": type(value).__name__}
                except BaseException as error:
                    actual = {"error": sdk.qualified_exception_class(type(error))}
                actual["warnings"] = [[item.category.__name__, str(item.message)] for item in emitted]
                if engine == "libephemeris" and index == 17:
                    self.assertEqual(actual, {"error": "builtins.ValueError", "warnings": []})
                    self.assertEqual(wanted, {"error": "builtins.TypeError", "warnings": []})
                elif engine == "libephemeris" and index in (21, 22):
                    self.assertEqual(wanted["value"], -99999999)
                    self.assertEqual(actual, {"error": "_native.NativeCalculationError", "warnings": []})
                else:
                    if engine == "swisseph":
                        self.assertEqual(wanted, {"error": "builtins.AttributeError", "warnings": []})
                    self.assertEqual(actual, wanted)
        print(f"{engine} Saros invocation cases={len(CASES)}")

    @unittest.skipUnless(sdk.ENGINE == "libephemeris" and sdk.LIB_PYTHON and sdk.SDK_DIGEST,
                         "requires the admitted LibEphemeris SDK")
    def test_selected_leb_invocation(self):
        self.compare_cases("libephemeris", sdk.LIB_PYTHON)

    @unittest.skipUnless(sdk.ENGINE == "swisseph" and sdk.SOURCE and sdk.SWISS_PYTHON and sdk.SDK_DIGEST,
                         "requires the admitted Swiss source")
    def test_selected_swiss_invocation(self):
        self.compare_cases("swisseph", sdk.SWISS_PYTHON)


if __name__ == "__main__":
    unittest.main()
