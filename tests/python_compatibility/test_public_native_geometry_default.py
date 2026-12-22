"""Public selected-engine geometry and metadata, without private constructors.

The original Swiss-default fixture constructed the removed private facade and
compared different engines. Use the actual public handle and exact results from
its identified selected SDK instead. Numeric words stay in subprocess memory;
only sanitized test outcomes are retained by the installed runner.
"""
import inspect
import json
import math
import struct
import subprocess
import unittest

from kerykeion import AstrologicalSubjectFactory
from kerykeion.ephemeris_backend import backend
from kerykeion.fixed_stars.catalog import FixedStarCatalog
from compatibility_paths import (
    LIB_SDK_BY_FACADE, NATIVE_LIB_VERSION, SOURCE_PYTHON, real_backend,
    sdk_backend_source_digest, select_real_backend,
)
from failures import expect_public_failure
from utc_sdk_support import LIB_PYTHON, SOURCE, SWISS_PYTHON, admitted_sdk_digest

CASES = [
    ("rad_midp", (0.2, 5.8)), ("deg_midp", (355.0, 20.0)),
    ("difdegn", (10.0, 355.0)), ("difdeg2n", (355.0, 20.0)),
    ("difrad2n", (0.2, 5.8)), ("radnorm", (-0.2,)),
    ("split_deg", (12.345, 0)), ("cotrans", ((12.0, 3.0, 2.0), 23.4)),
    ("cotrans_sp", ((12.0, 3.0, 2.0, 0.4, 0.1, 0.02), 23.4)),
]
# Retain finite declared-float obligations from the mixed legacy normalization
# and difference fixtures. These are input boundary witnesses, not tolerances,
# fitted corrections or stored expected results. Each engine supplies its oracle.
SNAP_BOUNDARY = 1e-13
BELOW_SNAP = math.nextafter(SNAP_BOUNDARY, 0.0)
ABOVE_SNAP = math.nextafter(SNAP_BOUNDARY, math.inf)
CASES.extend(("radnorm", (value,)) for value in (
    -math.tau, -2 * math.tau, -math.pi / 4, -0.0, 0.0, 1.0, -1e-14,
    BELOW_SNAP, -BELOW_SNAP, SNAP_BOUNDARY, -SNAP_BOUNDARY,
    ABOVE_SNAP, -ABOVE_SNAP,
))
CASES.extend(("deg_midp", arguments) for arguments in (
    (350.0, 10.0), (180.0, 0.0), (720.0, 0.0),
    (-1e-12, 179.999999999999), (0.0, 90.0), (10.0, 20.0),
))
CASES.extend(("rad_midp", arguments) for arguments in (
    (0.0, 1.0), (math.pi, 0.0), (2 * math.tau, 0.0), (0.0, -1e-13),
    (1.0, 2.0),
))
CASES.extend(("degnorm", (value,)) for value in (
    -720.0, -370.0, -360.0, -45.0, -0.0, 0.0, 45.0, 370.0, 720.0,
    BELOW_SNAP, -BELOW_SNAP, SNAP_BOUNDARY, -SNAP_BOUNDARY,
    ABOVE_SNAP, -ABOVE_SNAP, 5e-14, -5e-14,
))
for operation in ("difdegn", "difdeg2n"):
    CASES.extend((operation, arguments) for arguments in (
        (1.0, 0.0), (-1.0, 0.0), (180.0, 0.0), (-180.0, 0.0),
        (1e-14, 0.0), (-1e-14, 0.0), (-0.0, 0.0), (0.0, -0.0),
        (-360.0, 0.0), (-720.0, 0.0), (-180.0, 180.0),
    ))
CASES.extend(("difrad2n", arguments) for arguments in (
    (1.0, 0.0), (-1.0, 0.0), (math.pi, 0.0), (-math.pi, 0.0),
    (1e-14, 0.0), (-0.0, 0.0), (-math.tau, 0.0), (-2 * math.tau, 0.0),
    (-math.pi, math.pi),
))


def exact_words(value):
    """Keep numeric types, float bits and container kinds; never round a word."""
    if type(value) is float:
        return ["f64", struct.pack(">d", value).hex()]
    if type(value) is int:
        return ["int", str(value)]
    if type(value) in (tuple, list):
        return [type(value).__name__, [exact_words(item) for item in value]]
    raise TypeError("unexpected scalar SDK result type")


SDK_WORKER = r'''
import hashlib, importlib, json, pathlib, struct, sys

def exact_words(value):
    if type(value) is float:
        return ["f64", struct.pack(">d",value).hex()]
    if type(value) is int:
        return ["int",str(value)]
    if type(value) in (tuple,list):
        return [type(value).__name__,[exact_words(item) for item in value]]
    raise TypeError("unexpected scalar SDK result type")

name, expected = sys.argv[1:3]
sdk = importlib.import_module(name)
native = importlib.import_module("libephemeris._core") if name == "libephemeris" else sdk
path = pathlib.Path(native.__file__).resolve(strict=True)
assert path.is_relative_to(pathlib.Path(sys.prefix).resolve()), "foreign source SDK"
assert hashlib.sha256(path.read_bytes()).hexdigest() == expected, "source SDK digest differs"
requests = json.loads(sys.argv[3])
results = [exact_words(getattr(sdk,method)(*args)) for method,args in requests]
version = sdk.__version__ if name == "libephemeris" else sdk.version
print(json.dumps({"results":results,"version":version,"native_sha256":expected}))
'''


class NativeDefaultGeometryTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        """Require the previously admitted, backend/runtime-matched SDK input."""
        engine = real_backend()
        python = LIB_PYTHON if engine == "libephemeris" else SWISS_PYTHON
        digest = admitted_sdk_digest(engine)
        result = subprocess.run(
            [python or str(SOURCE_PYTHON), "-I", "-B", "-c", SDK_WORKER,
             engine, digest, json.dumps(CASES)],
            capture_output=True, text=True, timeout=60,
        )
        if result.returncode:
            raise RuntimeError(f"identified scalar SDK worker failed: {result.stderr}")
        cls.reference = json.loads(result.stdout)
        if cls.reference["native_sha256"] != digest:
            raise ValueError("geometry worker used a different SDK")

    def setUp(self):
        select_real_backend(backend.ephe)

    def tearDown(self):
        backend.ephe.reopen()

    def assert_sdk_geometry(self, name, arguments, expected):
        actual = exact_words(getattr(backend.ephe, name)(*arguments))
        self.assertTrue(actual == expected, "complete selected-SDK result types/bits differ")

    def test_all_pure_geometry_entries_serve_the_native_default(self):
        selected = backend.ephe.selected_backend
        for (name, arguments), expected in zip(CASES, self.reference["results"], strict=True):
            with self.subTest(operation=name, arguments=arguments, closed=False):
                self.assert_sdk_geometry(name, arguments, expected)
        # Compare every pure operation after close too, then prove none silently
        # reopened the calculation owner. The private owner binder is irrelevant.
        backend.ephe.close()
        with expect_public_failure(self, backend.EpheSessionClosedError):
            backend.ephe.calc_ut(2451545.0, 0)
        for (name, arguments), expected in zip(CASES, self.reference["results"], strict=True):
            with self.subTest(operation=name, arguments=arguments, closed=True):
                self.assert_sdk_geometry(name, arguments, expected)
        with expect_public_failure(self, backend.EpheSessionClosedError):
            backend.ephe.calc_ut(2451545.0, 0)
        self.assertEqual(backend.ephe.selected_backend, selected)

    def test_public_normalization_and_difference_signatures_and_scalar_refusals(self):
        for name in ("degnorm", "difdegn", "difdeg2n", "difrad2n"):
            operation = getattr(backend.ephe, name)
            parameters = ("x",) if name == "degnorm" else ("p1", "p2")
            with self.subTest(operation=name):
                self.assertEqual(tuple(inspect.signature(operation).parameters), parameters)
                valid = (45.0,) if name == "degnorm" else (1.0, 0.0)
                expected = next(words for (operation_name, arguments), words in
                                zip(CASES, self.reference["results"], strict=True)
                                if operation_name == name and arguments == valid)
                keywords = dict(zip(parameters, valid, strict=True))
                self.assertTrue(exact_words(operation(**keywords)) == expected,
                                "keyword scalar result differs from selected SDK")
                bad_arguments = ((None,), ("45",)) if name == "degnorm" else (
                    (None, 0.0), (0.0, None), ("45", 0.0), (0.0, "45"))
                for arguments in bad_arguments:
                    with expect_public_failure(self, TypeError):
                        operation(*arguments)
                with expect_public_failure(self, TypeError):
                    operation(bad=1.0)
                with expect_public_failure(self, TypeError):
                    operation(*((0.0,) * (len(parameters) + 1)))
                with expect_public_failure(self, OverflowError):
                    operation(*((10**1000,) * len(parameters)))

    def test_public_radian_normalization_and_midpoint_call_contracts(self):
        for name, parameters, valid in (
            ("radnorm", ("x",), (1.0,)),
            ("rad_midp", ("x", "y"), (0.0, 1.0)),
            ("deg_midp", ("x1", "x2"), (0.0, 90.0)),
        ):
            with self.subTest(operation=name):
                operation = getattr(backend.ephe, name)
                self.assertEqual(tuple(inspect.signature(operation).parameters), parameters)
                expected = next(words for (operation_name, arguments), words in
                                zip(CASES, self.reference["results"], strict=True)
                                if operation_name == name and arguments == valid)
                keywords = dict(zip(parameters, valid, strict=True))
                self.assertTrue(exact_words(operation(**keywords)) == expected,
                                "keyword scalar result differs from selected SDK")
                for index in range(len(valid)):
                    for bad in (None, "angle"):
                        arguments = valid[:index] + (bad,) + valid[index + 1:]
                        with expect_public_failure(self, TypeError):
                            operation(*arguments)
                with expect_public_failure(self, TypeError):
                    operation(*valid[:-1])
                with expect_public_failure(self, TypeError):
                    operation(*valid, 0.0)
                with expect_public_failure(self, TypeError):
                    operation(**keywords, bad=0.0)

    def test_native_version_remains_actual_even_closed(self):
        # The Rust SDK and Python wheel have different release numbers.
        # Verify both independently rather than reporting one as the other.
        if real_backend() == "libephemeris":
            expected_sdk = LIB_SDK_BY_FACADE[sdk_backend_source_digest(SOURCE)]
            self.assertEqual(self.reference["version"], expected_sdk)
            expected_native = NATIVE_LIB_VERSION
        else:
            expected_native = self.reference["version"]
        self.assertEqual(backend.ephe.__version__, expected_native)
        backend.ephe.close()
        self.assertEqual(backend.ephe.__version__, expected_native)

    def test_default_subject_session_retains_catalog_data_selection(self):
        selected = backend.ephe.selected_backend
        subject = AstrologicalSubjectFactory.from_birth_data(
            "Catalog owner", 1900, 12, 10, 18, 0,
            lat=51.5074, lng=-0.1278, tz_str="Europe/London", online=False,
        )
        entries = FixedStarCatalog.list_all()
        self.assertGreater(len(entries), 0)
        self.assertTrue(any(entry.name == "Regulus" for entry in entries))
        self.assertEqual(backend.ephe.selected_backend, selected)
        if real_backend() == "libephemeris":
            self.assertEqual(subject.sun.source, "LEB")
        else:
            self.assertIsNone(subject.sun.source)


if __name__ == "__main__":
    unittest.main()
