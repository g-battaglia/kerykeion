"""Public solar-duration transport and guarded factory fields.

Retain the meaningful assertions from the legacy mixed duration fixture without
recreating _require_open_session or _solar_gamma_duration. Actual Lib results
are compared bit-for-bit with the identified selected native SDK in memory.
Swiss's absent extension is an explicit negative contract, never a fallback.
"""
import inspect
import json
import os
from pathlib import Path
import struct
import subprocess
import unittest
from unittest.mock import patch

from compatibility_paths import EPHE_DIR, SOURCE_PYTHON, real_backend, select_real_backend
from kerykeion.ephemeris_backend import backend
from kerykeion.eclipses.factory import EclipseFactory
from test_differential_eclipses import CallbackEphe, eclipse_provider


QUIET_DAYS = (2451545.0, 2460310.5, 2459877.9583333335)
CENTRAL_DAYS = (2460409.28, 2460232.25, 2461619.9166666665)
FLAGS = (2, 0, 1, 4, 258, 32770, 33026, 65538, 66, -1, True, 1 << 40)
REQUESTS = [(day, flags) for day in QUIET_DAYS + CENTRAL_DAYS for flags in FLAGS]
INVALID_ARGUMENTS = (
    (None, 2), ("date", 2), (None, None), ("date", None),
    (CENTRAL_DAYS[0], None), (CENTRAL_DAYS[0], 3.5),
    (CENTRAL_DAYS[0], "flag"), (CENTRAL_DAYS[0], {}), ("date",),
)


def words(value):
    """Compare exact binary64 values without storing a numerical oracle."""
    if type(value) is not float:
        raise TypeError("solar-duration result is not a native float")
    return struct.pack(">d", value).hex()


SDK_WORKER = r'''
import hashlib, importlib, json, pathlib, struct, sys
expected, data_root, requests, image = sys.argv[1:]
sdk = importlib.import_module("libephemeris")
native = importlib.import_module("libephemeris._core")
path = pathlib.Path(native.__file__).resolve(strict=True)
assert path.is_relative_to(pathlib.Path(sys.prefix).resolve()), "foreign source SDK"
assert hashlib.sha256(path.read_bytes()).hexdigest() == expected, "source SDK digest differs"
sdk.set_ephe_path(data_root)
sdk.set_calc_mode("leb")
sdk.set_network_policy("sealed")
sdk.set_precision_tier("base")
sdk.set_leb_file(image)
observations = []
for args in json.loads(requests):
    # The consumer owns this documented ephemeris-bit projection, not a
    # numerical correction. Use the actual SDK on exactly the masked request.
    if len(args) == 2 and isinstance(args[0], (int, float)) and isinstance(args[1], int):
        day, flags = args
        if -(1 << 31) <= flags < (1 << 31):
            args = (day, flags & 7)
    try:
        value = sdk.calc_solar_eclipse_duration(*args)
    except (TypeError, OverflowError) as error:
        observations.append([type(error).__name__, str(error), vars(error)])
    else:
        assert type(value) is float
        observations.append(struct.pack(">d", value).hex())
print(json.dumps({"observations": observations, "native_sha256": expected}))
'''


class DurationProvider(CallbackEphe):
    """Return declared synthetic optional metadata through the supported seam."""
    def __init__(self, value=None, *, error=None):
        super().__init__()
        self.value = value
        self.error = error
        self.duration_calls = []

    def calc_solar_eclipse_duration(self, julian_day):
        self.duration_calls.append(julian_day)
        if self.error is not None:
            raise self.error
        return self.value


class PublicSolarDurationContractTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.reference = None
        if real_backend() == "libephemeris":
            native_sha256 = os.environ["KERYKEION_TEST_SDK_NATIVE_SHA256"]
            result = subprocess.run(
                [str(SOURCE_PYTHON), "-I", "-B", "-c", SDK_WORKER,
                 native_sha256, EPHE_DIR, json.dumps(REQUESTS + list(INVALID_ARGUMENTS)),
                 os.environ["KERYKEION_LEB_FILE"]],
                capture_output=True, text=True, timeout=240,
            )
            if result.returncode:
                raise RuntimeError("identified solar-duration SDK worker failed")
            response = json.loads(result.stdout)
            if response["native_sha256"] != native_sha256:
                raise ValueError("solar duration worker used a different SDK")
            cls.reference = response["observations"]
            if len(cls.reference) != len(REQUESTS) + len(INVALID_ARGUMENTS):
                raise ValueError("solar duration worker returned an incomplete observation set")

    def setUp(self):
        select_real_backend(backend.ephe)
        if real_backend() == "libephemeris":
            backend.ephe.select_leb(Path(os.environ["KERYKEION_LEB_FILE"]).resolve(strict=True))

    def tearDown(self):
        backend.ephe.reopen()

    def test_native_duration_signature_full_words_and_ephemeris_flag_mask(self):
        operation = getattr(backend.ephe, "calc_solar_eclipse_duration", None)
        if real_backend() == "swisseph":
            self.assertIsNone(operation, "Swiss must not invent the optional Lib extension")
            return
        signature = inspect.signature(operation)
        self.assertEqual(list(signature.parameters), ["jd_max", "flags"])
        self.assertEqual(signature.parameters["flags"].default, 2)
        for (day, flags), expected in zip(REQUESTS, self.reference[:len(REQUESTS)], strict=True):
            with self.subTest(day=day, flags=flags):
                if flags == 1 << 40:
                    with self.assertRaises(OverflowError) as caught:
                        operation(day, flags)
                    error = caught.exception
                    self.assertEqual([type(error).__name__, str(error), vars(error)], expected)
                    continue
                value = operation(day, flags)
                self.assertTrue(words(value) == expected, "selected-SDK duration word differs")
                if day in QUIET_DAYS:
                    self.assertEqual(value, 0.0)
                else:
                    self.assertGreater(value, 0.0)
                    self.assertLess(value, 20.0)

    def test_chart_observer_independence_and_closed_owner(self):
        operation = getattr(backend.ephe, "calc_solar_eclipse_duration", None)
        if real_backend() == "swisseph":
            backend.ephe.close()
            self.assertIsNone(getattr(backend.ephe, "calc_solar_eclipse_duration", None))
            backend.ephe.reopen()
            self.assertIsNone(getattr(backend.ephe, "calc_solar_eclipse_duration", None))
            return
        expected = words(operation(CENTRAL_DAYS[0]))
        with backend.ephemeris_session(zodiac_type="Sidereal", sidereal_mode="LAHIRI",
                                      perspective_type="Topocentric", topo=(80, -20, 1250)):
            self.assertEqual(words(backend.ephe.calc_solar_eclipse_duration(CENTRAL_DAYS[0], 65538)), expected)
        backend.ephe.close()
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.calc_solar_eclipse_duration(CENTRAL_DAYS[0])
        backend.ephe.reopen()
        self.assertEqual(words(backend.ephe.calc_solar_eclipse_duration(CENTRAL_DAYS[0])), expected)

    def test_declared_scalar_input_failures_precede_owner_calculation(self):
        if real_backend() == "swisseph":
            self.assertFalse(hasattr(backend.ephe, "calc_solar_eclipse_duration"))
            return
        backend.ephe.close()
        for arguments, expected in zip(INVALID_ARGUMENTS, self.reference[len(REQUESTS):], strict=True):
            with self.subTest(arguments_kind=tuple(type(item).__name__ for item in arguments)):
                with self.assertRaises(TypeError) as caught:
                    backend.ephe.calc_solar_eclipse_duration(*arguments)
                error = caught.exception
                self.assertEqual([type(error).__name__, str(error), vars(error)], expected)

    def test_public_factory_rounding_nulls_and_single_optional_call(self):
        for raw, expected in ((3.1234567, 3.1235), (0.0, None), (-1.0, None), (float("nan"), None)):
            provider = DurationProvider(raw)
            with eclipse_provider(provider), patch.object(
                    backend.ephe, "solar_eclipse_duration_minutes",
                    side_effect=AssertionError("legacy duration route")):
                result = EclipseFactory.search_global(2000, 1)
            self.assertEqual(len(result.solar_eclipses), 1)
            event = result.solar_eclipses[0]
            self.assertEqual(event.duration_minutes, expected)
            self.assertIn("duration_minutes", event.model_fields_set)
            self.assertEqual(provider.duration_calls, [event.maximum_jd])

    def test_public_factory_optional_absence_and_errors_preserve_omission(self):
        for absent, failure in ((True, None), (False, None), (False, ValueError("optional duration failure"))):
            provider = DurationProvider(None, error=failure)
            with eclipse_provider(provider), patch.object(
                    backend.ephe, "solar_eclipse_duration_minutes",
                    side_effect=AssertionError("legacy duration route")):
                if absent:
                    with patch.object(backend.ephe, "calc_solar_eclipse_duration", None):
                        result = EclipseFactory.search_global(2000, 1)
                else:
                    result = EclipseFactory.search_global(2000, 1)
            event = result.solar_eclipses[0]
            self.assertIsNone(event.duration_minutes)
            self.assertNotIn("duration_minutes", event.model_fields_set)
            self.assertEqual(provider.duration_calls, [] if absent else [event.maximum_jd])


if __name__ == "__main__":
    unittest.main()
