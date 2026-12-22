"""Compare raw magnitude invocation with an identified, external native SDK."""

import inspect
import json
import os
from pathlib import Path
import struct
import subprocess
import warnings

from kerykeion.ephemeris_backend import backend

CASES = [
    ([], {}), ([], {'bad': 0}), (['Spica'], {'star': 'Spica'}),
    (['Spica', 0], {}), (['Spica'], {'bad': 0}),
    ([], {'star': 'Spica'}), ([], {'star': None}), ([], {'sta': 'Spica'}),
    ([], {'star': 'Spica', 'bad': 0}), (['Spica'], {'star': None}),
    ([None, 0], {}), ([None], {}), ([1], {}), ([1.5], {}),
    ([{'kind': 'bytes'}], {}), ([{'kind': 'bytearray'}], {}),
    ([['Spica']], {}), ([{'kind': 'iter_error'}], {}),
    ([{'kind': 'iter_exit'}], {}), ([{'kind': 'text_iter'}], {}),
    ([{'kind': 'text_encode'}], {}), ([{'kind': 'text_str'}], {}),
    ([[{'kind': 'space'}]], {}), (['\ud800'], {}), (['Spica\0'], {}),
    (['Spica'], {}), ([{'kind': 'text_iter'}], {'bad': 0}),
    ([], {'star': {'kind': 'iter_error'}}),
    (['Spica'], {'bad': 0, 'star': 'Spica'}),
    ([], {'star': None, 'bad': 0}), (['Spica', 0, None], {}),
]

# Include typed catalog errors and both distinct lookup grammars.
CASES += [
    (["missing magnitude witness"], {}), (["²"], {}), ([""], {}),
    (["Sirius"], {}), ([",alCMa"], {}), (["1suffix"], {}),
]


def decode(value):
    if isinstance(value, list):
        return [decode(item) for item in value]
    if not isinstance(value, dict):
        return value
    tag = value["kind"]
    if tag == "bytes":
        return b"Spica"
    if tag == "bytearray":
        return bytearray(b"Spica")

    def fail(operation):
        cls = SystemExit if tag == "iter_exit" else RuntimeError
        error = cls("original magnitude " + operation)
        error.add_note("original magnitude note")
        raise error

    class Operand:
        def __iter__(self):
            fail("iteration")

        def isspace(self):
            fail("space")

    class Text(str):
        def __iter__(self):
            if tag == "text_iter":
                fail("iteration")
            return super().__iter__()

        def encode(self, *args, **kwargs):
            fail("encode")

        def __str__(self):
            if tag == "text_str":
                fail("str")
            return super().__str__()

    return Text("Spica") if tag.startswith("text_") else Operand()


def observe(operation, cases):
    rows = []
    for args, kwargs in cases:
        with warnings.catch_warnings(record=True) as emitted:
            warnings.simplefilter("always")
            try:
                pair = operation(*map(decode, args), **{key: decode(value) for key, value in kwargs.items()})
            except Exception as error:
                name = type(error).__name__
                result = {"error": name}
                # Third-party argument-conversion wording/notes differ between
                # CPython's C parser and PyO3. Catalog diagnostics are public.
                if name not in ("TypeError", "UnicodeEncodeError"):
                    result["message"] = str(error)
                    result["fields"] = {key: getattr(error, key) for key in ("star_id", "search_type")
                                        if hasattr(error, key)}
                    result["chained"] = error.__cause__ is not None or error.__context__ is not None
            else:
                assert type(pair) is tuple and len(pair) == 2
                assert type(pair[0]) is float and type(pair[1]) is str
                result = {"pair": [struct.pack("!d", pair[0]).hex(), pair[1]]}
            result["warnings"] = [[type(item.message).__name__, str(item.message)] for item in emitted]
            rows.append(result)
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
module = importlib.import_module("libephemeris._core") if engine == "libephemeris" else sdk
image = Path(module.__file__).resolve(strict=True)
assert image.is_relative_to(Path(sys.prefix).resolve())
assert hashlib.sha256(image.read_bytes()).hexdigest() == checksum
if engine == "swisseph":
    sdk.set_ephe_path(data)
print(json.dumps(observe(getattr(sdk, method), json.loads(cases))))
"""


def compare_magnitude(test, engine, method):
    test.assertEqual(backend.BACKEND_NAME, engine)
    ephe = backend.ephe
    data = os.environ.get("SWISSEPH_EPHE_DIR", str(Path.home() / ".kerykeion/sweph"))
    if engine == "swisseph":
        ephe.select_swiss()
        ephe.set_ephe_path(data)
    # Use the exact same observation functions in the isolated SDK process.
    code = inspect.getsource(decode) + "\n" + inspect.getsource(observe) + "\n" + WORKER
    process = subprocess.run(
        [os.environ["KERYKEION_SOURCE_PYTHON"], "-I", "-B", "-c", code,
         engine, os.environ["KERYKEION_TEST_SDK_NATIVE_SHA256"], data, method, json.dumps(CASES)],
        capture_output=True, text=True, timeout=30, check=True,
    )
    expected = json.loads(process.stdout)
    actual = observe(getattr(ephe, method), CASES)
    for index, (got, want) in enumerate(zip(actual, expected, strict=True)):
        with test.subTest(case=index):
            test.assertEqual(got, want)
