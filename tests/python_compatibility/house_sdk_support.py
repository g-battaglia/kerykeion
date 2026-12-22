"""Selected SDK house input and complete value/error observation."""

import json
import os
import struct
import subprocess
import warnings

import utc_sdk_support as sdk
from compatibility_paths import EPHE_DIR


OBSERVE = """
def decode(value):
    if isinstance(value, dict):
        if value["kind"] == "bytes":
            return value["value"].encode("latin-1")

        class AndOnce:
            calls = 0

            def __and__(self, mask):
                self.calls += 1
                if self.calls != 1:
                    raise AssertionError("solar flags inspected twice")
                return 0

        assert value["kind"] == "and_once"
        return AndOnce()
    if isinstance(value, (list, tuple)) and len(value) == 2:
        kind, item = value
        if kind == "bytes":
            return item.encode("ascii")
        if kind == "bytes_hex":
            return bytes.fromhex(item)
        return item
    return value

def word(value):
    if type(value) is float:
        return ["float", struct.pack(">d", value).hex()]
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
DRIVER = sdk.DRIVER + "import struct\n" + OBSERVE + """
if sys.argv[3] == "libephemeris":
    ephe.set_calc_mode("leb")
    ephe.set_network_policy("sealed")
    ephe.set_precision_tier("base")
    ephe.set_leb_file(sys.argv[5])
else:
    ephe.set_ephe_path(sys.argv[5])
if sys.argv[7] == "lahiri":
    ephe.set_sid_mode(1, 0.0, 0.0)
print(json.dumps([observe(ephe, sys.argv[6], args, kwargs)
                  for args, kwargs in json.loads(sys.argv[2])]))
"""
_context = {"struct": struct, "warnings": warnings, "qualified_exception_class": sdk.qualified_exception_class}
exec(OBSERVE, _context)
observe = _context["observe"]


def reference(test, engine, operation, cases, *, lahiri=False):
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
        [python, "-I", "-B", "-c", DRIVER, sdk.SOURCE, json.dumps(cases), engine,
         sdk.sdk_digest(engine), resource, operation, "lahiri" if lahiri else "default"],
        cwd="/tmp", env=env, capture_output=True, text=True, timeout=120,
    )
    test.assertEqual(result.returncode, 0, result.stderr)
    return owner, json.loads(result.stdout)


def compare(test, engine, operation, cases):
    owner, expected = reference(test, engine, operation, cases)
    for (args, kwargs), record in zip(cases, expected, strict=True):
        with test.subTest(args=args, kwargs=kwargs):
            test.assertEqual(observe(owner, operation, args, kwargs), record)
    print(f"{engine} {operation} exact cases={len(cases)}")
