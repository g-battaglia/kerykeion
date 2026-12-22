"""Selected-SDK clock words and public lifecycle, without retired owner protocols.

The held time/UTC suites mix useful ordinary clock behavior with reconstructed
private namespaces, operator callbacks and object-lifetime traces. This suite
retains the public obligations using the actual handle and its identified SDK.
Reference words remain in subprocess memory, never fixtures or output receipts.
"""
import json
import os
from pathlib import Path
import subprocess
import unittest
import warnings

from kerykeion.ephemeris_backend import backend
from compatibility_paths import EPHE_DIR, SOURCE_PYTHON, real_backend, select_real_backend
from failures import expect_public_failure
from test_public_native_geometry_default import exact_words
from utc_sdk_support import LIB_PYTHON, SWISS_PYTHON, sdk_digest


# Input requests only. The selected SDK computes every expected word afresh.
CIVIL_CASES = [
    (2000, 1, 1, 12, 0, 0.0, 1),
    (2016, 12, 31, 23, 59, 59.0, 1),
    (2016, 12, 31, 23, 59, 60.0, 1),
    (2017, 1, 1, 0, 0, 0.0, 1),
    (1900, 2, 28, 23, 0, 0.5, 0),
    (-100, 2, 29, 12, 0, 0.0, 0),
    (0, 2, 29, 12, 0, 0.0, 0),
]
PURE_CASES = [("utc_to_jd", fields) for fields in CIVIL_CASES]
PURE_CASES += [(name, (day, calendar))
               for name in ("jdut1_to_utc", "jdet_to_utc")
               for day in (2451545.0, 2457754.5)
               for calendar in (0, 1)]
# Subtracting a negative east-positive offset crosses into February 29 or March 1,
# actually exercising the public BCE/century leap rule rather than same-day math.
PURE_CASES += [("utc_time_zone", (year, 2, 28, 23, 30, 0.5, -11.25))
               for year in (-400, -100, -4, -1, 0, 1, 4, 100, 400, 1900, 2000)]
PURE_CASES += [
    ("utc_time_zone", (2000, 1, 1, 0, 0, 0.125, 5.5)),
    ("utc_time_zone", (2016, 12, 31, 23, 59, 60.5, 3.0)),
]
OWNER_CASES = [(name, (day,)) for name in ("sidtime", "time_equ")
               for day in (2451545.0, 2451575.0, 2451855.0)]
OWNER_CASES += [("sidtime0", (2451545.0, 23.4, 0.002))]


SDK_CLOCK_WORKER = r'''
import hashlib, importlib, json, pathlib, struct, sys

# This SDK is outside the candidate prefix and must match the admitted native
# binary. Configure the same existing data root before any owner-bound call.
name, expected, data_root, requests_json = sys.argv[1:5]
sdk = importlib.import_module(name)
native = importlib.import_module("libephemeris._core") if name == "libephemeris" else sdk
path = pathlib.Path(native.__file__).resolve(strict=True)
assert path.is_relative_to(pathlib.Path(sys.prefix).resolve()), "foreign source SDK"
assert hashlib.sha256(path.read_bytes()).hexdigest() == expected, "source SDK digest differs"
sdk.set_ephe_path(data_root)

def exact_words(value):
    if type(value) is float:
        return ["f64", struct.pack(">d", value).hex()]
    if type(value) is int:
        return ["int", str(value)]
    if type(value) in (tuple, list):
        return [type(value).__name__, [exact_words(item) for item in value]]
    raise TypeError("unexpected scalar SDK result type")

requests = json.loads(requests_json)
results = [exact_words(getattr(sdk, method)(*args)) for method, args in requests]
print(json.dumps({"results": results, "native_sha256": expected,
                  "asteroid_offset": exact_words(sdk.AST_OFFSET)}))
'''


class PublicNativeClockContractTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        """Admit the same native SDK/version/data composition as the controller."""
        engine = real_backend()
        python = LIB_PYTHON if engine == "libephemeris" else SWISS_PYTHON
        digest = sdk_digest(engine)
        if not digest:
            identity = json.loads(Path(os.environ["KERYKEION_TEST_SDK_ADMISSION"]).read_text())["source_backend"]
            if identity["backend"] != engine:
                raise ValueError("clock SDK admission backend differs")
            digest = identity["native_sha256"]
        cls.requests = PURE_CASES + OWNER_CASES
        result = subprocess.run(
            [python or str(SOURCE_PYTHON), "-I", "-B", "-c", SDK_CLOCK_WORKER,
             engine, digest, EPHE_DIR, json.dumps(cls.requests)],
            capture_output=True, text=True, timeout=120,
        )
        if result.returncode:
            raise RuntimeError(f"identified clock SDK worker failed: {result.stderr}")
        reference = json.loads(result.stdout)
        if reference["native_sha256"] != digest:
            raise ValueError("clock worker used a different SDK")
        cls.expected = reference["results"]
        cls.asteroid_offset = reference["asteroid_offset"]

    def setUp(self):
        select_real_backend(backend.ephe)

    def tearDown(self):
        backend.ephe.reopen()

    def test_complete_clock_result_types_and_bits_match_selected_sdk(self):
        for (name, arguments), expected in zip(self.requests, self.expected, strict=True):
            with self.subTest(operation=name, arguments=arguments):
                self.assertTrue(
                    exact_words(getattr(backend.ephe, name)(*arguments)) == expected,
                    "complete selected-SDK clock result types/bits differ",
                )

    def test_pure_utc_clocks_survive_close_without_reselecting_the_engine(self):
        selected = backend.ephe.selected_backend
        backend.ephe.close()
        for (name, arguments), expected in zip(PURE_CASES, self.expected[:len(PURE_CASES)], strict=True):
            with self.subTest(operation=name, arguments=arguments):
                self.assertTrue(
                    exact_words(getattr(backend.ephe, name)(*arguments)) == expected,
                    "pure UTC conversion changed with owner closure",
                )
        self.assertEqual(backend.ephe.selected_backend, selected)
        with expect_public_failure(self, backend.EpheSessionClosedError):
            backend.ephe.time_equ(2451545.0)

    def test_public_asteroid_offset_value_does_not_require_private_class_storage(self):
        self.assertTrue(exact_words(backend.ephe.AST_OFFSET) == self.asteroid_offset,
                        "public asteroid offset value/type differs from selected SDK")
        self.assertIs(type(backend.ephe.AST_OFFSET), int)
        self.assertEqual(backend.ephe.AST_OFFSET, 10000)

    def test_actual_leap_label_keeps_original_tt_continuity_assertion(self):
        before = backend.ephe.utc_to_jd(2016, 12, 31, 23, 59, 59.0)
        leap = backend.ephe.utc_to_jd(2016, 12, 31, 23, 59, 60.0)
        after = backend.ephe.utc_to_jd(2017, 1, 1, 0, 0, 0.0)
        for first, second in ((before, leap), (leap, after)):
            # This exact pre-existing public invariant is retained, not relaxed.
            # Native numerical transport above is independently bit-exact.
            self.assertLess(abs(second[0] - first[0] - 1.0 / 86400.0), 1e-9)
            self.assertGreater(second[1], first[1])

    def test_clock_keywords_and_required_arguments(self):
        swiss = real_backend() == "swisseph"
        calendar = "cal" if swiss else "calendar"
        offset = "offset" if swiss else "timezone_offset"
        for (name, arguments), expected in zip(PURE_CASES, self.expected[:len(PURE_CASES)], strict=True):
            with self.subTest(operation=name, arguments=arguments):
                clock = getattr(backend.ephe, name)
                keyword = offset if name == "utc_time_zone" else calendar
                self.assertEqual(exact_words(clock(*arguments[:-1], **{keyword: arguments[-1]})), expected)
        for name, arguments in (
            ("utc_to_jd", CIVIL_CASES[0][:-2]),
            ("jdet_to_utc", ()),
            ("jdut1_to_utc", ()),
            ("utc_time_zone", PURE_CASES[-1][1][:-1]),
        ):
            with self.subTest(operation=name), expect_public_failure(self, TypeError):
                getattr(backend.ephe, name)(*arguments)

    def test_ordinary_calendar_and_clock_rejections(self):
        for name in ("jdet_to_utc", "jdut1_to_utc"):
            with self.subTest(operation=name), expect_public_failure(self, ValueError):
                getattr(backend.ephe, name)(2451545.0, 99)
        with warnings.catch_warnings(record=True) as emitted:
            warnings.simplefilter("always")
            with expect_public_failure(self, TypeError):
                backend.ephe.jdut1_to_utc(None)
        self.assertEqual(emitted, [])
        with expect_public_failure(self, backend.Error):
            backend.ephe.utc_to_jd(2000, 13, 1, 12, 0, 0.0)
        with expect_public_failure(self, backend.Error):
            backend.ephe.utc_to_jd(2000, 1, 1, 24, 0, 0.0)

    def test_offset_inverse_and_leap_label(self):
        original = (2000, 1, 1, 0, 0, 0.125)
        shifted = backend.ephe.utc_time_zone(*original, 5.5)
        restored = backend.ephe.utc_time_zone(*shifted, -5.5)
        self.assertEqual(restored[:5], original[:5])
        self.assertLess(abs(restored[5] - original[5]), 1e-9)
        leap = backend.ephe.utc_time_zone(2016, 12, 31, 23, 59, 60.5, 3.0)
        self.assertEqual(leap[3:5], (20, 59))
        self.assertLess(abs(leap[5] - 60.5), 1e-9)

    def test_seasonal_equation_signs_and_owner_closed_error_are_retained(self):
        winter = backend.ephe.time_equ(2451575.0)
        autumn = backend.ephe.time_equ(2451855.0)
        self.assertIs(type(winter), float)
        self.assertTrue(-0.02 < winter < 0.0 < autumn < 0.02)
        backend.ephe.close()
        with expect_public_failure(self, backend.EpheSessionClosedError):
            backend.ephe.time_equ(2451545.0)


if __name__ == "__main__":
    unittest.main()
