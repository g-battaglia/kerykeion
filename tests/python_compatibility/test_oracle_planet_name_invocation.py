"""Compare the original body-name invocations to the admitted SDKs."""

import json
import os
import subprocess
import unittest

import utc_sdk_support as sdk

INVOCATIONS = [
    ([0], {}),
    ([], {"planet": 0}),
    ([], {}),
    ([], {"bad": 0}),
    ([0, 1], {}),
    ([None], {}),
    ([1.5], {}),
    ([0], {"planet": 1}),
    ([0], {"bad": 1}),
    ([], {"planet": 0, "bad": 1}),
    ([], {"x": 0}),
    ([0], {"x": 0}),
    ([], {"planet": None}),
    ([], {"planet": 2**31}),
    ([], {"planet": "1"}),
    ([], {"planet": 1}),
]

OBSERVE = """
def observe(owner, args, kwargs):
    try:
        result = owner.get_planet_name(*args, **kwargs)
    except Exception as error:
        return {"error": qualified_exception_class(type(error))}
    return {"value": result, "type": type(result).__name__}
"""
DRIVER = sdk.DRIVER + OBSERVE + """
print(json.dumps([observe(ephe, args, kwargs) for args, kwargs in json.loads(sys.argv[2])]))
"""
_context = {"qualified_exception_class": sdk.qualified_exception_class}
exec(OBSERVE, _context)
observe = _context["observe"]


class OraclePlanetNameInvocationTests(unittest.TestCase):
    def compare_cases(self, engine, python):
        cases = INVOCATIONS
        env = {key: value for key, value in os.environ.items() if not key.startswith("KERYKEION_")}
        env["KERYKEION_BACKEND"] = engine
        result = subprocess.run(
            [python, "-I", "-B", "-c", DRIVER, sdk.SOURCE, json.dumps(cases), engine, sdk.SDK_DIGEST],
            capture_output=True, text=True, env=env, cwd="/tmp", timeout=90,
        )
        self.assertEqual(result.returncode, 0, result.stderr)
        owner = sdk.backend.ephe
        self.addCleanup(owner.reopen)
        if engine == "swisseph":
            owner.select_analytical()
        else:
            owner.select_leb(os.environ.get("KERYKEION_LEB_FILE", str(sdk.DATA)))
        for (args, kwargs), expected in zip(cases, json.loads(result.stdout), strict=True):
            with self.subTest(args=args, kwargs=kwargs):
                self.assertEqual(observe(owner, args, kwargs), expected)
        print(f"{engine} get_planet_name exact invocations={len(cases)}")

    def test_selected_swiss_invocation(self):
        self.compare_cases("swisseph", sdk.SWISS_PYTHON)

    def test_original_leb_invocation(self):
        self.compare_cases("libephemeris", sdk.LIB_PYTHON)


if __name__ == "__main__":
    unittest.main()
