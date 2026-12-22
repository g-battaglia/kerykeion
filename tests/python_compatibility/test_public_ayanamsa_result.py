"""Public ayanamsa offsets and returned flags on selected installed handles."""

import importlib.abc
import inspect
import json
import math
import os
from pathlib import Path
import sys
import unittest


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from compatibility_paths import real_backend, select_real_backend
from configuration_setter_sdk_support import CONFIGURE, reference, sdk
from failures import expect_public_failure
from kerykeion import _native  # noqa: E402
from kerykeion.ephemeris_backend import backend  # noqa: E402

JD = 2460111.0208333335
DATA = Path(os.environ.get("KERYKEION_LEB_FILE", Path.home() / ".libephemeris/leb/base_core.leb2"))
SDK_EXTENDED_UT = sdk.DRIVER + CONFIGURE + """
mode, masks = json.loads(sys.argv[2])
day = float(sys.argv[6])
ephe.set_sid_mode(*mode)
offsets = []
for mask in masks:
    flags, value = ephe.get_ayanamsa_ex_ut(day, mask)
    offsets.append((flags, value.hex()))
position, flags = ephe.calc_ut(day, 0, 66)
print(json.dumps([offsets, [value.hex() for value in position], flags]))
"""


class PublicAyanamsaResultTests(unittest.TestCase):
    def setUp(self):
        self.restore_backend()

    def tearDown(self):
        self.restore_backend()

    def restore_backend(self):
        if real_backend() == "libephemeris":
            backend.ephe.select_leb(DATA)
        else:
            select_real_backend(backend.ephe, analytical=True)

    def sdk_extended_ut(self, masks, *, mode=(0,), engine=None):
        _, results = reference(
            self, engine or real_backend(), (mode, masks), SDK_EXTENDED_UT, str(JD),
        )
        return results

    def assert_sdk_offset(self, result, expected):
        self.assertIs(type(result), tuple)
        flags, value = result
        self.assertIs(type(flags), int)
        self.assertIs(type(value), float)
        self.assertTrue(math.isfinite(value))
        self.assertEqual([flags, value.hex()], expected)

    def test_source_name_catalog_low_byte_and_unknown_modes(self):
        backend.ephe.select_leb(str(DATA))
        signature = inspect.signature(backend.ephe.get_ayanamsa_name)
        self.assertEqual(list(signature.parameters), ["sidmode"])
        for mode in range(47):
            name = backend.ephe.get_ayanamsa_name(mode)
            self.assertIs(type(name), str)
            self.assertTrue(name)
            self.assertEqual(name, backend.ephe.get_ayanamsa_name(mode | 256))
        for mode in (47, 48, 255, -1):
            self.assertEqual(backend.ephe.get_ayanamsa_name(mode), "")
        with expect_public_failure(self, OverflowError):
            backend.ephe.get_ayanamsa_name(2**80 + 1)
        with expect_public_failure(self, TypeError):
            backend.ephe.get_ayanamsa_name("1")

    def test_source_name_metadata_is_session_free_and_patchable(self):
        backend.ephe.select_leb(str(DATA))
        expected = backend.ephe.get_ayanamsa_name(1)
        backend.ephe.close()
        try:
            self.assertTrue(backend.ephe.get_ayanamsa_name(0))
            self.assertEqual(backend.ephe.get_ayanamsa_name(257), expected)
            self.assertTrue(backend.ephe.is_closed)
        finally:
            backend.ephe.reopen()

    def test_source_signature_default_and_actual_native_flags(self):
        signature = inspect.signature(backend.ephe.get_ayanamsa_ex_ut)
        self.assertEqual(list(signature.parameters), ["tjdut", "flags"])
        self.assertEqual(signature.parameters["flags"].default, 0)
        masks = (0, 2)
        offsets, _, _ = self.sdk_extended_ut(masks)
        for flags, expected in zip(masks, offsets, strict=True):
            result = backend.ephe.get_ayanamsa_ex_ut(JD, flags)
            self.assert_sdk_offset(result, expected)

    def test_open_session_mode_is_inherited_without_changing_owner(self):
        (expected,), _, _ = self.sdk_extended_ut((2,), mode=(1,))
        default = backend.ephe.get_ayanamsa_ex_ut(JD, 0)
        identity = backend.ephe.data_identity()
        with backend.ephemeris_session(zodiac_type="Sidereal", sidereal_mode="LAHIRI"):
            result = backend.ephe.get_ayanamsa_ex_ut(JD, 2)
            self.assert_sdk_offset(result, expected)
            self.assertEqual(backend.ephe.current_config.sidereal_mode, "LAHIRI")
            self.assertEqual(backend.ephe.data_identity(), identity)
        self.assertNotEqual(result[1], default[1])
        self.assertEqual(backend.ephe.get_ayanamsa_ex_ut(JD, 0), default)

    def test_user_epoch_parameters_reach_native_owner(self):
        (expected,), _, _ = self.sdk_extended_ut((2,), mode=(255, 2451545.0, 24.0))
        with backend.ephemeris_session(
            zodiac_type="Sidereal", sidereal_mode="USER",
            custom_ayanamsa_t0=2451545.0, custom_ayanamsa_ayan_t0=24.0,
        ):
            actual = backend.ephe.get_ayanamsa_ex_ut(JD, 2)
            self.assert_sdk_offset(actual, expected)
        with expect_public_failure(self, ValueError):
            with backend.ephemeris_session(zodiac_type="Sidereal", sidereal_mode="USER"):
                self.fail("admitted a custom mode without epoch parameters")

    def test_masks_dates_and_closed_owner_refuse(self):
        masks = (-1, 1, 4, 512, 1024, 4096, 16384)
        offsets, _, _ = self.sdk_extended_ut(masks)
        for flags, expected in zip(masks, offsets, strict=True):
            with self.subTest(flags=flags):
                self.assert_sdk_offset(backend.ephe.get_ayanamsa_ex_ut(JD, flags), expected)
        with expect_public_failure(self, TypeError):
            backend.ephe.get_ayanamsa_ex_ut(JD, "2")
        with expect_public_failure(self, _native.NativeCalculationError):
            backend.ephe.get_ayanamsa_ex_ut(float("nan"), 0)
        backend.ephe.close()
        with expect_public_failure(self, backend.EpheSessionClosedError):
            backend.ephe.get_ayanamsa_ex_ut(JD, 0)
        backend.ephe.reopen()
        self.assertTrue(math.isfinite(backend.ephe.get_ayanamsa_ex_ut(JD, 0)[1]))

    def test_mean_speed_sidereal_masks_use_real_extended_native_entry(self):
        backend.ephe.select_leb(str(DATA))
        masks = (2, 64, 66, 258, 65538, 65858)
        offsets, position, flags = self.sdk_extended_ut(masks, engine="libephemeris")
        for mask, expected in zip(masks, offsets, strict=True):
            with self.subTest(mask=mask):
                returned, value = backend.ephe.get_ayanamsa_ex_ut(JD, mask)
                self.assertEqual([returned, value.hex()], expected)
        self.assertNotEqual(offsets[2][1], offsets[0][1])
        words, returned = backend.ephe.calc_ut(JD, 0, 66)
        self.assertEqual([value.hex() for value in words], position)
        self.assertEqual(returned, flags)

    def test_returned_word_is_not_reconstructed_by_facade(self):
        backend.ephe.select_leb(str(DATA))
        masks = (0, 258, 65538)
        offsets, _, _ = self.sdk_extended_ut(masks, engine="libephemeris")
        for mask, expected in zip(masks, offsets, strict=True):
            with self.subTest(mask=mask):
                flags, value = backend.ephe.get_ayanamsa_ex_ut(JD, mask)
                self.assertEqual([flags, value.hex()], expected)
                self.assertNotEqual(flags, mask)

    def test_explicit_leb_native_result_and_selection_identity(self):
        self.assertTrue(DATA.is_file(), "existing explicit Base LEB image required")
        masks = (0, 2)
        offsets, _, _ = self.sdk_extended_ut(masks, engine="libephemeris")
        for flags, expected in zip(masks, offsets, strict=True):
            self.assert_sdk_offset(backend.ephe.get_ayanamsa_ex_ut(JD, flags), expected)
        self.assertEqual(backend.ephe.data_identity()["engine"], "libephemeris")
        self.assertEqual(backend.ephe.selected_backend, "leb")


if __name__ == "__main__":
    unittest.main()
