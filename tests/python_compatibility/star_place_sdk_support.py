"""Direct SDK witnesses for the original fixed-star position invocations."""

import inspect
import json
import os
from pathlib import Path
import struct
import subprocess
import tempfile
import warnings

from kerykeion.ephemeris_backend import backend

JD = 2451545.0
BASE = ["Spica", JD]
INVOCATIONS = [
    (BASE, {}),
    (BASE + [2], {}),
    ([], {"star": "Spica", "tjdet": JD}),
    ([], {}),
    (["Spica"], {}),
    (BASE + [2, 0], {}),
    ([], {"bad": 0}),
    (BASE, {"star": "Spica"}),
    (BASE, {"tjdet": JD}),
    (BASE + [2], {"flags": 2}),
    (["Spica"], {"tjdet": JD}),
    (["Spica"], {"bad": 0}),
    (BASE, {"bad": 0}),
    ([None, JD], {}),
    ([0, JD], {}),
    (["Spica", None], {}),
    (BASE, {"flags": None}),
    (BASE, {"flags": 0.5}),
    (["Spica", {"kind": "float_error"}], {}),
    (BASE, {"flags": {"kind": "index"}}),
    ([None, None], {"flags": None}),
]
SWISS_EXTRAS = [
    (BASE, {"flags": 2**65}),
    ([{"kind": "bytes"}, JD], {}),
    (["Spica\0", JD], {}),
    (["\ud800", JD], {}),
    (["Spica", {"kind": "float_error"}], {"flags": None}),
    (BASE, {"flags": 4}),
    (BASE, {"flags": 260}),
    (BASE, {"flags": 258}),
]


def decode(value):
    """Resolve input-only index/int protocols without reference name storage."""
    if isinstance(value, list):
        return [decode(item) for item in value]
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
    if value["kind"] == "bytes":
        return bytes.fromhex("5370696361")
    return Index() if value["kind"] == "index" else IntOnly()



def observe(operation, cases):
    rows = []
    for args, kwargs in cases:
        with warnings.catch_warnings(record=True) as emitted:
            warnings.simplefilter("always")
            try:
                result = operation(*map(decode, args), **{k: decode(v) for k, v in kwargs.items()})
            except Exception as error:
                name = type(error).__name__
                row = {"error": name}
                # The C and PyO3 binders format conversion failures differently.
                if name not in ("TypeError", "OverflowError", "UnicodeEncodeError"):
                    row.update(message=str(error), chained=error.__context__ is not None
                               or error.__cause__ is not None)
                    row["fields"] = {key: getattr(error, key) for key in ("star_id", "search_type")
                                     if hasattr(error, key)}
                if isinstance(error, RuntimeError) and str(error) == "original float failure":
                    row["original_note"] = "original float note" in error.__notes__
            else:
                assert type(result) is tuple and len(result) == 3
                words, canonical, flags = result
                assert type(words) is tuple and len(words) == 6
                assert all(type(word) is float for word in words)
                assert type(canonical) is str and type(flags) is int
                row = {"result": [struct.pack("!6d", *words).hex(), canonical, flags]}
            row["warnings"] = [[item.category.__name__, str(item.message)] for item in emitted]
            rows.append(row)
    return rows


WORKER = """
import hashlib
import importlib
import json
from pathlib import Path
import struct
import sys
import warnings

engine, checksum, data, method, cases = sys.argv[1:]
sdk = importlib.import_module(engine)
native = importlib.import_module("libephemeris._core") if engine == "libephemeris" else sdk
image = Path(native.__file__).resolve(strict=True)
assert image.is_relative_to(Path(sys.prefix).resolve())
assert hashlib.sha256(image.read_bytes()).hexdigest() == checksum
if engine == "libephemeris":
    sdk.set_calc_mode("leb")
    sdk.set_network_policy("sealed")
    sdk.set_leb_file(data)
    assert [row["path"] for row in sdk.get_leb_inventory()["files"]] == [data]
else:
    sdk.set_ephe_path(data)
print(json.dumps(observe(getattr(sdk, method), json.loads(cases))))
"""


def compare_places(test, method, engine, *, catalog=True):
    test.assertEqual(backend.BACKEND_NAME, engine)
    ephe = backend.ephe
    cases = INVOCATIONS if engine == "libephemeris" else INVOCATIONS + SWISS_EXTRAS
    cases = cases + [
        (["missing invocation star", JD], {}),
        (["Spica", JD, 2306], {}),
        (["Sirius", 2460310.5, 258], {}),
    ]
    if method.endswith("_ut"):
        cases = [(args, {"tjdut" if name == "tjdet" else name: value
                         for name, value in kwargs.items()}) for args, kwargs in cases]
    with tempfile.TemporaryDirectory() as directory:
        if engine == "libephemeris":
            image = Path(os.environ["KERYKEION_LEB_FILE"]).resolve(strict=True)
            data = Path(directory) / image.name
            data.symlink_to(image)
            ephe.select_leb(str(data))
        else:
            data = (Path(os.environ.get("SWISSEPH_EPHE_DIR", Path.home() / ".kerykeion/sweph"))
                    if catalog else Path(directory))
            if catalog:
                test.assertTrue((data / "sefstars.txt").is_file())
                ephe.select_swiss()
            else:
                ephe.select_analytical()
            ephe.set_ephe_path(str(data))
        test.addCleanup(ephe.set_ephe_path, None)
        code = inspect.getsource(decode) + "\n" + inspect.getsource(observe) + "\n" + WORKER
        process = subprocess.run(
            [os.environ["KERYKEION_SOURCE_PYTHON"], "-I", "-B", "-c", code,
             engine, os.environ["KERYKEION_TEST_SDK_NATIVE_SHA256"], str(data), method,
             json.dumps(cases)],
            capture_output=True, text=True, timeout=30, check=True,
        )
        expected = json.loads(process.stdout)
        actual = observe(getattr(ephe, method), cases)
        for index, ((args, _), got, want) in enumerate(zip(cases, actual, expected, strict=True)):
            with test.subTest(case=index):
                if engine == "swisseph" and not catalog and method.startswith("fixstar2") and args[0:1] in (
                    ["missing invocation star"], ["Sirius"],
                ):
                    # The pinned Rust SDK checks the catalog before entering
                    # the C extended lookup. Preserve that native diagnostic.
                    envelope = {"error": "Error", "chained": False, "fields": {}, "warnings": []}
                    name = args[0].replace(" ", "").lower()
                    test.assertEqual(want, {
                        **envelope,
                        "message": f"swisseph.{method}: error, swe_fixstar(): could not find star name {name}",
                    })
                    test.assertEqual(got, {
                        **envelope,
                        "message": f"swisseph.{method}: fixstar_mag: SwissEph file "
                                   f"'sefstars.txt' not found in PATH '{data}/'",
                    })
                    continue
                test.assertTrue(got == want, f"SDK invocation differs at case {index}: "
                                f"{got.get('error', 'value')} / {want.get('error', 'value')}")
