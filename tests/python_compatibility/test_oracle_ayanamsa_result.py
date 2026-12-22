"""Pinned Lib SDK ayanamsa result words and configuration restoration."""

import json
import os
import subprocess
import unittest

import utc_sdk_support as sdk

CASES = [(jd, flags, mode) for jd in (2451545.0, 2460111.0208333335)
         for flags in (0, 2, 64, 66, 258, 65538, 65858) for mode in ("default", "FAGAN_BRADLEY", "LAHIRI", "USER")]
NAME_CASES = list(range(47)) + [47, 48, 255, -1, 256, 257, 2**80 + 1, -257]

DRIVER = sdk.DRIVER + """
ephe.set_calc_mode("leb")
ephe.set_network_policy("sealed")
ephe.set_precision_tier("base")
ephe.set_leb_file(sys.argv[5])
modes = {"default": 0, "FAGAN_BRADLEY": 0, "LAHIRI": 1, "USER": 255}
values = []
for jd, flags, mode in json.loads(sys.argv[2]):
    ephe.set_sid_mode(modes[mode], 2451545.0 if mode == "USER" else 0.0,
                      24.0 if mode == "USER" else 0.0)
    word, value = ephe.get_ayanamsa_ex_ut(jd, flags)
    values.append([word, value.hex()])
names = []
for mode in json.loads(sys.argv[6]):
    try:
        names.append({"value": ephe.get_ayanamsa_name(mode)})
    except Exception as error:
        names.append({"error": qualified_exception_class(type(error))})
print(json.dumps([values, names]))
"""


class OracleAyanamsaResultTests(unittest.TestCase):
    def test_default_named_user_mask_cases_retain_actual_flags(self):
        owner = sdk.backend.ephe
        image = os.environ.get("KERYKEION_LEB_FILE", str(sdk.DATA))
        owner.select_leb(image)
        self.addCleanup(owner.reopen)
        env = {key: value for key, value in os.environ.items() if not key.startswith("KERYKEION_")}
        result = subprocess.run(
            [sdk.LIB_PYTHON, "-I", "-B", "-c", DRIVER, sdk.SOURCE, json.dumps(CASES),
             "libephemeris", sdk.SDK_DIGEST, image, json.dumps(NAME_CASES)],
            cwd="/tmp", env=env, capture_output=True, text=True, timeout=120,
        )
        self.assertEqual(result.returncode, 0, result.stderr)
        values, names = json.loads(result.stdout)
        for mode, reference in zip(NAME_CASES, names, strict=True):
            with self.subTest(mode=mode):
                try:
                    actual = {"value": owner.get_ayanamsa_name(mode)}
                except Exception as error:
                    actual = {"error": sdk.qualified_exception_class(type(error))}
                self.assertEqual(actual, reference)
        for (jd, flags, mode), reference in zip(CASES, values, strict=True):
            with self.subTest(day=jd, flags=flags, mode=mode):
                before = owner.get_ayanamsa_ex_ut(jd, flags)
                if mode == "default":
                    actual = before
                else:
                    options = dict(zodiac_type="Sidereal", sidereal_mode=mode)
                    if mode == "USER":
                        options.update(custom_ayanamsa_t0=2451545.0, custom_ayanamsa_ayan_t0=24.0)
                    with sdk.backend.ephemeris_session(**options):
                        actual = owner.get_ayanamsa_ex_ut(jd, flags)
                    self.assertEqual(owner.get_ayanamsa_ex_ut(jd, flags), before)
                self.assertIs(type(actual), tuple)
                self.assertIs(type(actual[0]), int)
                self.assertEqual([actual[0], actual[1].hex()], reference)
        print(f"Lib ayanamsa exact values={len(CASES)} names={len(NAME_CASES)}")


if __name__ == "__main__":
    unittest.main()
