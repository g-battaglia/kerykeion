"""Public TT ayanamsa uses the selected native clock and preserves session state."""

import inspect
import unittest

from compatibility_paths import real_backend
from configuration_setter_sdk_support import CONFIGURE, reference, sdk
from failures import expect_public_failure
from kerykeion import _native

backend = sdk.backend
TT = 2460111.0208333335
TT_DRIVER = sdk.DRIVER + CONFIGURE + """
rows = []
for day, mode, flags in json.loads(sys.argv[2]):
    ephe.set_sid_mode(*mode)
    word, value = ephe.get_ayanamsa_ex(day, flags)
    rows.append([ephe.get_ayanamsa(day).hex(), word, value.hex()])
print(json.dumps(rows))
"""


class PublicTTAyanamsaTests(unittest.TestCase):
    def test_mean_signature_float_and_native_tt_not_ut(self):
        requests = [(day, (0,), 64) for day in (2451545.0, TT)]
        owner, expected = reference(self, real_backend(), requests, TT_DRIVER)
        self.assertEqual(list(inspect.signature(owner.get_ayanamsa).parameters), ["tjdet"])
        for (day, _, _), (word, _, _) in zip(requests, expected, strict=True):
            value = owner.get_ayanamsa(tjdet=day)
            self.assertIs(type(value), float)
            self.assertEqual(value.hex(), word)
            self.assertNotEqual(value, owner.get_ayanamsa_ut(day))

    def test_public_mean_and_extended_tt_results(self):
        owner, [(mean, flags, extended)] = reference(self, real_backend(), [(TT, (0,), 2)], TT_DRIVER)
        self.assertEqual(owner.get_ayanamsa(TT).hex(), mean)
        value = owner.get_ayanamsa_ex(TT, 2)
        self.assertEqual((value[0], value[1].hex()), (flags, extended))

    def test_lahiri_user_configuration_and_selection_survive(self):
        requests = [(TT, mode, 64) for mode in ((1,), (255, 2451545.0, 24.0))]
        owner, expected = reference(self, real_backend(), requests, TT_DRIVER)
        identity = owner.data_identity()
        before = owner.get_ayanamsa(TT)
        for mode, (word, _, _) in zip(("LAHIRI", "USER"), expected, strict=True):
            options = dict(zodiac_type="Sidereal", sidereal_mode=mode)
            if mode == "USER":
                options.update(custom_ayanamsa_t0=2451545.0, custom_ayanamsa_ayan_t0=24.0)
            with self.subTest(mode=mode), backend.ephemeris_session(**options):
                self.assertEqual(owner.get_ayanamsa(TT).hex(), word)
                self.assertEqual(owner.data_identity(), identity)
                self.assertEqual(owner.current_config.sidereal_mode, mode)
            self.assertEqual(owner.get_ayanamsa(TT), before)
        with expect_public_failure(self, ValueError):
            with backend.ephemeris_session(zodiac_type="Sidereal", sidereal_mode="USER"):
                pass
        self.assertEqual(owner.get_ayanamsa(TT), before)

    def test_extended_signature_composed_masks_and_explicit_leb(self):
        requests = [(TT, (0,), flags) for flags in (0, 2, 64, 66, 258, 65538, 65858)]
        requests.append((TT, (27,), 64))
        owner, expected = reference(self, "libephemeris", requests, TT_DRIVER)
        signature = inspect.signature(owner.get_ayanamsa_ex)
        self.assertEqual(list(signature.parameters), ["tjdet", "flags"])
        self.assertEqual(signature.parameters["flags"].default, 0)
        for (_, _, flags), (mean, returned, word) in zip(requests[:-1], expected[:-1], strict=True):
            result = owner.get_ayanamsa_ex(TT, flags)
            self.assertIs(type(result), tuple)
            self.assertIs(type(result[0]), int)
            self.assertIs(type(result[1]), float)
            self.assertEqual((result[0], result[1].hex()), (returned, word))
            self.assertEqual(owner.get_ayanamsa(TT).hex(), mean)
        self.assertEqual(owner.selected_backend, "leb")
        with backend.ephemeris_session(zodiac_type="Sidereal", sidereal_mode="TRUE_CITRA"):
            mean, flags, word = expected[-1]
            self.assertEqual(owner.get_ayanamsa(TT).hex(), mean)
            actual_flags, actual = owner.get_ayanamsa_ex(TT, 64)
            self.assertEqual((actual_flags, actual.hex()), (flags, word))

    def test_flag_masks_invalid_days_and_owner_lifecycle(self):
        requests = [(TT, (0,), flags) for flags in (-1, 1, 4, 512, 1024, 4096)]
        owner, expected = reference(self, real_backend(), requests, TT_DRIVER)
        with expect_public_failure(self, TypeError):
            owner.get_ayanamsa(None)
        with expect_public_failure(self, _native.NativeCalculationError):
            owner.get_ayanamsa(float("nan"))
        for (_, _, flags), (_, returned, word) in zip(requests, expected, strict=True):
            with self.subTest(flags=flags):
                actual_flags, actual = owner.get_ayanamsa_ex(TT, flags)
                self.assertEqual((actual_flags, actual.hex()), (returned, word))
        with expect_public_failure(self, TypeError):
            owner.get_ayanamsa_ex(TT, "2")
        owner.close()
        with expect_public_failure(self, backend.EpheSessionClosedError):
            owner.get_ayanamsa(TT)
        owner.reopen()
        self.assertEqual(owner.get_ayanamsa(TT).hex(), expected[0][0])


if __name__ == "__main__":
    unittest.main()
