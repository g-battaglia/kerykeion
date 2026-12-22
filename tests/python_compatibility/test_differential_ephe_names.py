"""Public descriptive metadata against the matching isolated ephemeris engine.

Names are retained only in child-process RAM. No positions, alternate engines
or Python object-protocol fixtures participate in these metadata operations.
"""

import contextlib
import io
import json
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from compatibility_paths import real_backend
from installed_differential import admit_lib_snapshot, differential


def snapshot():
    from kerykeion.ephemeris_backend import backend

    ephe = backend.ephe
    result = {}
    bodies = tuple(range(-1, 24)) + (40, 55, 58, 999, 10000, 10001, 10004,
                                     10042, 999999, 9000, 9001, 9501, 9999)
    for body in bodies:
        name = ephe.get_planet_name(body)
        assert type(name) is str
        result["planet/" + str(body)] = name
    modes = tuple(range(61)) + (255, 256, 257, 512, 65536, 65537)
    for mode in modes:
        name = ephe.get_ayanamsa_name(mode)
        assert type(name) is str
        result["ayanamsa/" + str(mode)] = name
    result["keyword/planet"] = ephe.get_planet_name(planet=4)
    result["keyword/ayanamsa"] = ephe.get_ayanamsa_name(sidmode=1)

    # C-wrapper argument-conversion layout is outside the typed compatibility contract. The ordinary declared
    # integer arguments still reject malformed values with a clear diagnostic.
    for name in ("get_planet_name", "get_ayanamsa_name"):
        for value in (None, "bad", 1.5):
            try:
                getattr(ephe, name)(value)
            except Exception as error:
                assert str(error)
                result["invalid/" + name + "/" + repr(value)] = True
            else:
                raise AssertionError("invalid metadata argument accepted: " + name)

    # Native metadata is independent of a live calculation session. The same
    # selected catalogue remains the owner after closing; no reopen is needed.
    ephe.close()
    for body in (0, 1, 4, 17, 10001, 9501, 999999):
        result["closed/planet/" + str(body)] = ephe.get_planet_name(body)
        assert result["closed/planet/" + str(body)] == result["planet/" + str(body)]
    for mode in (0, 1, 17, 46, 255, 257):
        result["closed/ayanamsa/" + str(mode)] = ephe.get_ayanamsa_name(mode)
        assert result["closed/ayanamsa/" + str(mode)] == result["ayanamsa/" + str(mode)]
    return result


class EpheNamesDifferential(unittest.TestCase):
    def test_public_metadata_names_match_swiss_source(self):
        differential(self, Path(__file__))

    def test_negative_modes_fail_before_an_unsafe_native_table_read(self):
        # Negative C remainders index before the source's static name array.
        # That undefined memory read is a pathological input under the typed input contract, rather
        # than a descriptive name to reproduce in the checked native binding.
        from kerykeion.ephemeris_backend.backend import ephe

        for mode in (-1, -256, -257):
            with self.subTest(mode=mode):
                with self.assertRaises(Exception) as captured:
                    ephe.get_ayanamsa_name(mode)
                self.assertIn("non-negative", str(captured.exception))


def lib_snapshot(root):
    """Check the selected SDK or wheel before reading names and signed modes."""
    from kerykeion.ephemeris_backend import backend

    admit_lib_snapshot(backend, root)
    result = snapshot()
    for mode in (-1, -256, -257):
        value = backend.ephe.get_ayanamsa_name(mode)
        assert type(value) is str
        result["signed-mode/" + str(mode)] = value
    return result


class LibEpheNamesDifferential(unittest.TestCase):
    def test_public_metadata_names_match_lib_source(self):
        differential(self, Path(__file__))

    def test_negative_modes_use_the_native_safe_low_byte(self):
        from kerykeion.ephemeris_backend.backend import ephe
        for mode in (-1, -256, -257):
            with self.subTest(mode=mode):
                value = ephe.get_ayanamsa_name(mode)
                self.assertIs(type(value), str)
                self.assertEqual(value, ephe.get_ayanamsa_name(mode & 255))


if __name__ == "__main__":
    if "--snapshot" in sys.argv:
        sys.path.insert(0, sys.argv[-1])
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            value = lib_snapshot(Path(sys.argv[-1])) if real_backend() == "libephemeris" else snapshot()
        print(json.dumps(value, ensure_ascii=True))
    else:
        selected = "LibEpheNamesDifferential" if real_backend() == "libephemeris" else "EpheNamesDifferential"
        unittest.main(defaultTest=selected)
