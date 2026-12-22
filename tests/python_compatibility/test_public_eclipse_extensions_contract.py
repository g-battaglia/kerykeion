"""Public Lib eclipse extensions and their absent Swiss capabilities."""
import inspect
import json
import os
from pathlib import Path
import subprocess
import unittest
from unittest.mock import patch

from compatibility_paths import EPHE_DIR, SOURCE_PYTHON, real_backend, select_real_backend
from failures import assert_raises_public
from kerykeion.eclipses.factory import EclipseFactory
from kerykeion.ephemeris_backend import backend
from test_differential_eclipses import CallbackEphe, eclipse_provider
from test_public_native_geometry_default import exact_words


SEED = 2460409.28
MAXIMUM = "sol_eclipse_max_time"
SAROS = "get_saros_number"
REQUESTS = [
    (MAXIMUM, (day, lat, lon, 0.0, radius))
    for day in (2451545.0, 2460310.5, SEED)
    for lat, lon in ((None, None), (41.9, 12.5), (32.7767, -96.797))
    for radius in (0.125, 0.5, 0.0, -0.125)
]
REQUESTS.extend(
    (MAXIMUM, (day, 32.7767, -96.797, 1250.0))
    for day in (2451545.0, 2460310.5, SEED)
)
REQUESTS.extend(
    (MAXIMUM, (SEED, lat, lon, 0.0, 0.125, flags))
    for lat, lon in ((None, None), (32.7767, -96.797))
    for flags in (None, 0, 4, 258, 65538, "ignored", {})
)
REQUESTS.extend([
    (SAROS, (SEED,)), (SAROS, (SEED, "SOLAR")), (SAROS, (2460394.5, "LUNAR")),
    (SAROS, (2451545.0, "solar")), (SAROS, (2451545.0, "lunar")),
])

SDK_WORKER = r'''
import hashlib, json, pathlib, struct, sys
import libephemeris as sdk
from libephemeris import _core

expected, directory, requests, *images = sys.argv[1:]
native = pathlib.Path(_core.__file__).resolve(strict=True)
assert native.is_relative_to(pathlib.Path(sys.prefix).resolve())
assert hashlib.sha256(native.read_bytes()).hexdigest() == expected
sdk.set_calc_mode("leb")
sdk.set_network_policy("sealed")
sdk.set_ephe_path(directory)
sdk.set_precision_tier("base")
if images:
    image, = images
    sdk.set_leb_file(image)

def words(value):
    if type(value) is float:
        return ["f64", struct.pack(">d", value).hex()]
    if type(value) is int:
        return ["int", str(value)]
    assert type(value) is tuple
    return ["tuple", [words(item) for item in value]]

def invoke(name, args):
    # The public maximum accepts an inert flags object. The SDK Python
    # wrapper extracts i32 before its native method ignores that operand.
    if name == "sol_eclipse_max_time" and len(args) == 6:
        args = args[:5]
    return words(getattr(sdk, name)(*args))

print(json.dumps([invoke(name, args) for name, args in json.loads(requests)]))
'''


class EclipseMetadataProvider(CallbackEphe):
    def __init__(self, saros, maximum):
        super().__init__()
        self.answers = (saros, maximum)
        self.metadata_calls = []

    @staticmethod
    def value(answer):
        if isinstance(answer, Exception):
            raise answer
        return answer

    def get_saros_number(self, day, kind):
        self.metadata_calls.append(("saros", day, kind))
        return self.value(self.answers[0])

    def sol_eclipse_max_time(self, day):
        self.metadata_calls.append(("maximum", day))
        return self.value(self.answers[1])


class PublicEclipseExtensionsContractTests(unittest.TestCase):
    def setUp(self):
        select_real_backend(backend.ephe)
        if real_backend() == "libephemeris":
            backend.ephe.select_leb(Path(os.environ["KERYKEION_LEB_FILE"]).resolve(strict=True))

    def tearDown(self):
        backend.ephe.reopen()

    def test_maximum_and_saros_complete_selected_sdk_words(self):
        if real_backend() == "swisseph":
            for name in (MAXIMUM, SAROS):
                self.assertFalse(hasattr(backend.ephe, name))
            return
        self.assertEqual(str(inspect.signature(backend.ephe.sol_eclipse_max_time)),
                         "(jd_approx, lat=None, lon=None, altitude=0.0, search_range=0.125, flags=2)")
        self.assertEqual(str(inspect.signature(backend.ephe.get_saros_number)),
                         "(jd_eclipse, eclipse_type='solar')")
        result = subprocess.run(
            [str(SOURCE_PYTHON), "-I", "-B", "-c", SDK_WORKER,
             os.environ["KERYKEION_TEST_SDK_NATIVE_SHA256"], EPHE_DIR, json.dumps(REQUESTS),
             os.environ["KERYKEION_LEB_FILE"]],
            capture_output=True, text=True, timeout=240,
        )
        self.assertEqual(result.returncode, 0, "identified eclipse SDK worker failed")
        for (name, args), expected in zip(REQUESTS, json.loads(result.stdout), strict=True):
            with self.subTest(operation=name, request=args):
                value = getattr(backend.ephe, name)(*args)
                self.assertTrue(exact_words(value) == expected, "selected-SDK word differs")
                if name == MAXIMUM and len(args) >= 5 and args[4] <= 0.0:
                    self.assertLessEqual(abs(value[0] - args[0]), abs(args[4]))
        self.assertGreater(backend.ephe.get_saros_number(SEED), 0)
        self.assertGreater(backend.ephe.get_saros_number(2460394.5, "LUNAR"), 0)

    def test_incomplete_observer_and_invalid_saros_kind(self):
        if real_backend() == "swisseph":
            for name in (MAXIMUM, SAROS):
                self.assertFalse(hasattr(backend.ephe, name))
            return
        for site in ({"lat": 32.7}, {"lon": -96.8}):
            with self.subTest(site=site):
                assert_raises_public(ValueError, lambda: backend.ephe.sol_eclipse_max_time(SEED, **site))
        for kind in (None, 3, "unknown", " solar "):
            with self.subTest(kind=kind):
                assert_raises_public(ValueError, lambda: backend.ephe.get_saros_number(SEED, kind))
        for call in (
            lambda: backend.ephe.sol_eclipse_max_time(None),
            lambda: backend.ephe.sol_eclipse_max_time(SEED, search_range=None),
            lambda: backend.ephe.sol_eclipse_max_time(SEED, 32.7, -96.8, altitude=None),
            lambda: backend.ephe.get_saros_number(None),
        ):
            assert_raises_public(TypeError, call)
        for operation in (backend.ephe.get_saros_number, backend.ephe.sol_eclipse_max_time):
            assert_raises_public(TypeError, operation)
            assert_raises_public(TypeError, lambda: operation(SEED, bad=0))

    def test_maximum_chart_independence_and_closed_catalog(self):
        if real_backend() == "swisseph":
            for name in (MAXIMUM, SAROS):
                with self.assertRaises(AttributeError):
                    getattr(backend.ephe, name)
            backend.ephe.close()
            for name in (MAXIMUM, SAROS):
                self.assertFalse(hasattr(backend.ephe, name))
            return
        site = (32.7767, -96.797)
        maximum = backend.ephe.sol_eclipse_max_time
        saros = backend.ephe.get_saros_number
        expected = exact_words(maximum(SEED, *site))
        catalog = saros(SEED)
        for flags in (None, 0, 4, 258, 65538, "ignored", {}):
            self.assertEqual(exact_words(maximum(SEED, *site, flags=flags)), expected)
        with backend.ephemeris_session(zodiac_type="Sidereal", sidereal_mode="LAHIRI",
                                      perspective_type="Topocentric", topo=(80, -20, 1250)):
            self.assertEqual(exact_words(maximum(SEED, *site)), expected)
        backend.ephe.close()
        self.assertEqual(saros(SEED), catalog)
        with self.assertRaises(backend.EpheSessionClosedError):
            maximum(SEED)
        backend.ephe.reopen()
        self.assertEqual(exact_words(maximum(SEED, *site)), expected)
        self.assertEqual(exact_words(maximum(SEED, altitude="ignored")), exact_words(maximum(SEED)))

    def test_factory_metadata_callbacks_round_and_preserve_absence(self):
        for answer, maximum, expected_saros, expected_gamma in (
            ("1234", (SEED, -0.1234567), 1234, -0.123457),
            (0, None, None, None),
            (-99999999, ValueError("optional maximum"), None, None),
            (ValueError("optional Saros"), (SEED, 0.1234567), None, 0.123457),
        ):
            provider = EclipseMetadataProvider(answer, maximum)
            with eclipse_provider(provider):
                result = EclipseFactory.search_global(2000, 1)
            solar, = result.solar_eclipses
            lunar, = result.lunar_eclipses
            self.assertEqual(solar.saros, expected_saros)
            self.assertEqual(lunar.saros, expected_saros)
            self.assertEqual(solar.gamma, expected_gamma)
            self.assertEqual("saros" in solar.model_fields_set, expected_saros is not None)
            self.assertEqual("gamma" in solar.model_fields_set, expected_gamma is not None)
            self.assertEqual(provider.metadata_calls, [
                ("saros", solar.maximum_jd, "solar"), ("maximum", solar.maximum_jd),
                ("saros", lunar.maximum_jd, "lunar"),
            ])
        provider = EclipseMetadataProvider(1, (SEED, 1.0))
        with (eclipse_provider(provider), patch.object(backend.ephe, SAROS, None),
              patch.object(backend.ephe, MAXIMUM, None),
              patch.object(backend.ephe, "solar_eclipse_saros", side_effect=AssertionError("legacy Saros")),
              patch.object(backend.ephe, "solar_eclipse_gamma", side_effect=AssertionError("legacy gamma"))):
            result = EclipseFactory.search_global(2000, 1)
        self.assertEqual(provider.metadata_calls, [])
        self.assertNotIn("saros", result.solar_eclipses[0].model_fields_set)
        self.assertNotIn("saros", result.lunar_eclipses[0].model_fields_set)
        self.assertNotIn("gamma", result.solar_eclipses[0].model_fields_set)
