"""Check raw node and apsis calls against the admitted SDK with matching inputs."""
from contextlib import nullcontext
import json
import os
from pathlib import Path
import struct
import subprocess
from tempfile import TemporaryDirectory
import warnings

from compatibility_paths import EPHE_DIR
import utc_sdk_support as sdk


SWISS_AVAILABLE = sdk.ENGINE == "swisseph" and sdk.SOURCE and sdk.SWISS_PYTHON and sdk.SDK_DIGEST
LIB_AVAILABLE = sdk.ENGINE == "libephemeris" and sdk.LIB_PYTHON and sdk.SDK_DIGEST

OBSERVE = '''
def decode(value):
    if not isinstance(value, dict):
        return value

    class Index:
        def __index__(self):
            return 1

    class IntOnly:
        def __int__(self):
            return 1

    class FloatFailure:
        def __float__(self):
            error = RuntimeError("original float failure")
            error.add_note("original float note")
            error.add_note("while processing 'value'")
            raise error

    if value["kind"] == "float_error":
        return FloatFailure()
    return Index() if value["kind"] == "index" else IntOnly()

def observe(owner, operation, args, kwargs):
    with warnings.catch_warnings(record=True) as emitted:
        warnings.simplefilter("always")
        try:
            value = getattr(owner, operation)(*[decode(x) for x in args],
                                              **{key: decode(x) for key, x in kwargs.items()})
        except Exception as error:
            record = {"error": type(error).__name__, "message": str(error),
                      "fields": vars(error), "args": list(error.args),
                      "context_none": error.__context__ is None,
                      "cause_none": error.__cause__ is None,
                      "suppressed": error.__suppress_context__}
        else:
            assert type(value) is tuple and len(value) == 4
            assert all(type(row) is tuple and len(row) == 6 for row in value)
            assert all(type(word) is float for row in value for word in row)
            record = {"words": [[struct.pack(">d", word).hex() for word in row] for row in value]}
    record["warnings"] = [[w.category.__name__, str(w.message)] for w in emitted]
    return record
'''
DRIVER = sdk.DRIVER + 'import struct\n' + OBSERVE + '''
resource, operation = sys.argv[5:7]
if sys.argv[3] == "libephemeris":
    ephe.set_calc_mode("leb")
    ephe.set_network_policy("sealed")
    ephe.set_precision_tier("base")
    ephe.set_leb_file(resource)
else:
    ephe.set_ephe_path(resource)
print(json.dumps([observe(ephe, operation, args, kwargs) for args, kwargs in json.loads(sys.argv[2])]))
'''
_CONTEXT = {"struct": struct, "warnings": warnings}
exec(OBSERVE, _CONTEXT)
observe = _CONTEXT["observe"]


def compare(test, operation, invocations):
    lib = sdk.ENGINE == "libephemeris"
    resource = os.environ.get("KERYKEION_LEB_FILE", str(sdk.DATA)) if lib else EPHE_DIR
    # Send original operands to both arms, including out-of-range masks.
    env = {key: value for key, value in os.environ.items() if not key.startswith("KERYKEION_")}
    env.update(KERYKEION_BACKEND=sdk.ENGINE, PYTHONDONTWRITEBYTECODE="1")
    python = sdk.LIB_PYTHON if lib else sdk.SWISS_PYTHON
    result = subprocess.run(
        [python, "-I", "-B", "-c", DRIVER, sdk.SOURCE, json.dumps(invocations),
         sdk.ENGINE, sdk.SDK_DIGEST, resource, operation],
        cwd="/tmp", env=env, capture_output=True, text=True, timeout=90,
    )
    test.assertEqual(result.returncode, 0, "admitted node/apse oracle failed")
    expected = json.loads(result.stdout)
    owner = sdk.backend.ephe
    if lib:
        owner.select_leb(resource)
    else:
        owner.select_swiss()
        owner.set_ephe_path(resource)
    test.addCleanup(owner.reopen)
    for index, ((args, kwargs), reference) in enumerate(zip(invocations, expected, strict=True)):
        with test.subTest(operation=operation, case=index):
            actual = observe(owner, operation, args, kwargs)
            if "error" in reference:
                test.assertEqual(actual, reference)
            else:
                test.assertTrue(actual == reference, "complete node/apse result or warning differs")
    print(f"{sdk.ENGINE} {operation} exact invocations={len(invocations)}")


BASE_GROUPS = ("core", "asteroids", "exotics", "apogee")
NUMERIC_DRIVER = DRIVER[:DRIVER.index("print(json.dumps([observe")] + '''
single = Path(sys.argv[7])
directory = Path(resource).parent
rows = []
selected = None
for day, body, method, flags, grouped, mode in json.loads(sys.argv[2]):
    if sys.argv[3] == "libephemeris":
        if grouped is not selected:
            # The ephemeris path selects JPL/SPK data, not the LEB tier.
            # Point the SDK at the primary image in the intended directory;
            # clearing the override could instead select a bundled image.
            primary = Path(resource) if grouped else single / Path(resource).name
            ephe.set_leb_file(primary)
            paths = [Path(row["path"]) for row in ephe.get_leb_inventory()["files"]]
            expected = [directory / f"base_{group}.leb2" for group in ("core", "asteroids", "exotics", "apogee")] if grouped else [primary]
            assert paths == expected, (paths, expected)
            selected = grouped
        if mode == "TOP":
            ephe.set_topo(12.5, 41.9, 100)
        elif mode:
            ephe.set_sid_mode(getattr(ephe, "SIDM_" + mode),
                              2451545.0 if mode == "USER" else 0.0,
                              24.7 if mode == "USER" else 0.0)
    rows.append(observe(ephe, operation, [day, body, method, flags], {}))
print(json.dumps(rows))
'''


def expected_error(kind, args):
    return {"error": kind, "args": args, "message": str(tuple(args)) if len(args) > 1 else args[0],
            "fields": {}, "warnings": [], "context_none": True, "cause_none": True, "suppressed": False}


def assert_lib_ut_diagnostic(test, actual, reference, day, body):
    """Require the typed public handler, SDK diagnostic and original identifier."""
    owner = sdk.backend.ephe
    if body in (-1, 10, 11, 12, 13):
        detail = f"nodes/apsides for body id {body} are not implemented."
        test.assertEqual(reference, expected_error("Error", [f"nod_aps: {detail}"]))
        handler = sdk.backend.Error
    else:
        detail = f"unknown body ID: {body}"
        test.assertEqual(reference, {**expected_error("UnknownBodyError", [detail]),
                                     "fields": {"message": detail, "body_id": body}})
        handler = sdk.backend.UnknownBodyError
    test.assertEqual(actual, reference, f"UT node diagnostic at JD {day} for body {body}")
    test.assertIs(getattr(owner, reference["error"]), handler)


def compare_numeric(test, operation, cases):
    lib = sdk.ENGINE == "libephemeris"
    # The original fixture selects the Base image even during Extended qualification.
    resource = sdk.DATA if lib else EPHE_DIR
    env = {key: value for key, value in os.environ.items() if not key.startswith("KERYKEION_")}
    env.update(KERYKEION_BACKEND=sdk.ENGINE, PYTHONDONTWRITEBYTECODE="1")
    python = sdk.LIB_PYTHON if lib else sdk.SWISS_PYTHON
    with TemporaryDirectory(prefix="node-apsis-single-leb-") as single:
        if lib:
            # The SDK Runtime otherwise discovers sibling files even with an explicit image.
            (Path(single) / resource.name).symlink_to(resource)
        result = subprocess.run(
            [python, "-I", "-B", "-c", NUMERIC_DRIVER, sdk.SOURCE, json.dumps(cases),
             sdk.ENGINE, sdk.SDK_DIGEST, str(resource), operation, single],
            cwd="/tmp", env=env, capture_output=True, text=True, timeout=120,
        )
    test.assertEqual(result.returncode, 0, "admitted numeric node/apse reference failed")
    expected = json.loads(result.stdout)
    owner = sdk.backend.ephe
    test.addCleanup(owner.reopen)
    if not lib:
        owner.select_analytical()
        owner.set_ephe_path(EPHE_DIR)
    selected = None
    diagnostics = 0
    for index, ((day, body, method, flags, grouped, mode), reference) in enumerate(zip(cases, expected, strict=True)):
        with test.subTest(operation=operation, case=index):
            if lib and grouped is not selected:
                if grouped:
                    owner.select_leb_directory(resource.parent, "base")
                    paths = [resource.parent / f"base_{group}.leb2" for group in BASE_GROUPS]
                else:
                    owner.select_leb(resource)
                    paths = [resource]
                test.assertEqual(owner.get_leb_inventory()["files"], list(map(str, paths)))
                selected = grouped
            scope = nullcontext()
            if mode == "TOP":
                scope = sdk.backend.ephemeris_session(perspective_type="Topocentric", topo=(12.5, 41.9, 100))
            elif mode:
                extra = {"custom_ayanamsa_t0": 2451545.0, "custom_ayanamsa_ayan_t0": 24.7} if mode == "USER" else {}
                scope = sdk.backend.ephemeris_session(zodiac_type="Sidereal", sidereal_mode=mode, **extra)
            with scope:
                actual = observe(owner, operation, [day, body, method, flags], {})
            if lib and operation == "nod_aps_ut" and body in (-1, 10, 11, 12, 13, 10001, 999999):
                assert_lib_ut_diagnostic(test, actual, reference, day, body)
                diagnostics += 1
            elif "error" in reference:
                test.assertEqual(actual, reference)
            else:
                test.assertTrue(actual == reference, "complete node/apse result or warning differs")
    print(f"{sdk.ENGINE} {operation} numeric cases={len(cases)} public diagnostics={diagnostics}")
