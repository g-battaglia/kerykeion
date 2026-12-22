"""Exact angular and horizontal outputs and selected SDK diagnostics."""

import json
import os
import struct
import math
import subprocess
import warnings

import utc_sdk_support as sdk
from compatibility_paths import EPHE_DIR


OBSERVE = """
def decode(value):
    if isinstance(value, list):
        return [decode(item) for item in value]
    if not isinstance(value, dict):
        return value
    kind = value["kind"]
    if kind == "decimal":
        from decimal import Decimal
        return Decimal(value["value"])
    if kind == "fraction":
        from fractions import Fraction
        return Fraction(1, 4)
    if kind == "complex":
        return 1 + 2j
    if kind == "huge_int":
        return 10**1000

    class FloatFailure:
        def __float__(self):
            error = RuntimeError("original float failure")
            error.add_note("original float note")
            error.add_note("while processing 'value'")
            raise error

    assert kind == "float_error"
    return FloatFailure()

def word(value):
    if type(value) is float:
        return ["float", "nan" if math.isnan(value) else struct.pack(">d", value).hex()]
    if type(value) is tuple:
        return ["tuple", [word(item) for item in value]]
    return [type(value).__name__, value]

def observe(owner, operation, args, kwargs):
    with warnings.catch_warnings(record=True) as emitted:
        warnings.simplefilter("always")
        try:
            value = getattr(owner, operation)(*map(decode, args),
                                              **{key: decode(value) for key, value in kwargs.items()})
            record = {"value": word(value)}
        except Exception as error:
            record = {"error": qualified_exception_class(type(error))}
    record["warnings"] = [[item.category.__name__, str(item.message)] for item in emitted]
    return record
"""

DRIVER = sdk.DRIVER + "import math, struct\n" + OBSERVE + """
if sys.argv[3] == "libephemeris":
    ephe.set_calc_mode("leb")
    ephe.set_network_policy("sealed")
    ephe.set_precision_tier("base")
    ephe.set_leb_file(sys.argv[5])
else:
    ephe.set_ephe_path(sys.argv[5])
print(json.dumps([observe(ephe, sys.argv[6], args, kwargs)
                  for args, kwargs in json.loads(sys.argv[2])]))
"""
_context = {"struct": struct, "math": math, "warnings": warnings, "qualified_exception_class": sdk.qualified_exception_class}
exec(OBSERVE, _context)
observe = _context["observe"]


def compare(test, engine, operation, cases):
    owner = sdk.backend.ephe
    test.addCleanup(owner.reopen)
    if engine == "libephemeris":
        resource = os.environ.get("KERYKEION_LEB_FILE", str(sdk.DATA))
        owner.select_leb(resource)
        python = sdk.LIB_PYTHON
    else:
        resource = EPHE_DIR
        owner.select_analytical()
        owner.set_ephe_path(resource)
        python = sdk.SWISS_PYTHON
    env = {key: value for key, value in os.environ.items() if not key.startswith("KERYKEION_")}
    env["KERYKEION_BACKEND"] = engine
    result = subprocess.run(
        [python, "-I", "-B", "-c", DRIVER, sdk.SOURCE, json.dumps(cases),
         engine, sdk.sdk_digest(engine), resource, operation],
        cwd="/tmp", env=env, capture_output=True, text=True, timeout=120,
    )
    test.assertEqual(result.returncode, 0, result.stderr)
    for (args, kwargs), expected in zip(cases, json.loads(result.stdout), strict=True):
        with test.subTest(operation=operation, args=args, kwargs=kwargs):
            actual = observe(owner, operation, args, kwargs)
            # Full turns can have different zero signs across engines. Compare the
            # selected SDK's actual binary64 word, not a Python modulo result.
            test.assertEqual(actual, expected)
    print(f"{engine} {operation} exact cases={len(cases)}")
