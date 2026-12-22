"""Four public Swiss ayanamsa entries in isolated immutable Source processes.

Only manual Julian-day/mode/flag inputs persist. Results and exact bitwise
comparisons remain in RAM; no reference values or residuals are stored.
"""

import contextlib
import io
import json
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from installed_differential import differential
from compatibility_paths import real_backend


def typed(value):
    if type(value) is float:
        return ["float", value.hex()]
    if type(value) is tuple:
        assert len(value) == 2 and type(value[0]) is int and type(value[1]) is float
        return ["tuple", value[0], value[1].hex()]
    raise AssertionError("unexpected public ayanamsa type: " + type(value).__name__)


def snapshot():
    from kerykeion.ephemeris_backend import backend

    ephe = backend.ephe
    ephe.set_ephe_path(backend.EPHE_DATA_PATH or None)
    result = {}
    modes = ((0, 0.0, 0.0), (1, 0.0, 0.0), (18, 0.0, 0.0),
             (255, 2451545.0, 23.5), (257, 2451545.0, 0.0))
    for mode, epoch, offset in modes:
        ephe.set_sid_mode(mode, epoch, offset)
        for day in (2451545.0, 2451545.25, 1700000.5, 0.0):
            key = str((mode, epoch, offset, day))
            for name in ("get_ayanamsa_ut", "get_ayanamsa"):
                result[name + "/" + key] = typed(getattr(ephe, name)(day))
            for flags in (0, 2, 4, 64, 66, 68, 258, 65538):
                for name in ("get_ayanamsa_ex_ut", "get_ayanamsa_ex"):
                    result[name + "/" + key + "/" + str(flags)] = typed(getattr(ephe, name)(day, flags))
        # The current public setter is read once for every call; a former mode
        # must never leak through a previously prepared request or result cache.
        ephe.set_sid_mode(0, 0.0, 0.0)
        result["reset/" + str(mode)] = typed(ephe.get_ayanamsa_ut(2451545.0))
    result["keyword/mean-ut"] = typed(ephe.get_ayanamsa_ut(tjdut=2451545.0))
    result["keyword/mean-tt"] = typed(ephe.get_ayanamsa(tjdet=2451545.0))
    result["keyword/extended-ut"] = typed(ephe.get_ayanamsa_ex_ut(tjdut=2451545.0, flags=2))
    result["keyword/extended-tt"] = typed(ephe.get_ayanamsa_ex(tjdet=2451545.0, flags=2))
    for name, args in (("get_ayanamsa", (None,)), ("get_ayanamsa_ut", ("bad",)),
                       ("get_ayanamsa_ex", (2451545.0, "bad")),
                       ("get_ayanamsa_ex_ut", (None, 2))):
        try:
            getattr(ephe, name)(*args)
        except Exception as error:
            assert str(error), "raw admission must provide a clear diagnostic"
            result["invalid/" + name] = True
        else:
            raise AssertionError("invalid public ayanamsa input accepted")
    return result


class EpheAyanamsaDifferential(unittest.TestCase):
    def test_four_public_sidereal_entries_match_swiss_source(self):
        differential(self, Path(__file__))

    def test_native_declared_defaults_and_closed_owner(self):
        from kerykeion.ephemeris_backend import backend

        ephe = backend.ephe
        ephe.set_sid_mode(1)
        for name in ("get_ayanamsa_ex", "get_ayanamsa_ex_ut"):
            operation = getattr(ephe, name)
            if real_backend() == "libephemeris":
                self.assertEqual(operation(2451545.0), operation(2451545.0, 0))
            else:
                with self.assertRaisesRegex(TypeError, "function missing required argument 'flags'"):
                    operation(2451545.0)
        ephe.close()
        try:
            for name, args in (("get_ayanamsa", (2451545.0,)),
                               ("get_ayanamsa_ut", (2451545.0,)),
                               ("get_ayanamsa_ex", (2451545.0, 2)),
                               ("get_ayanamsa_ex_ut", (2451545.0, 2))):
                with self.subTest(name=name):
                    with self.assertRaises(backend.EpheSessionClosedError):
                        getattr(ephe, name)(*args)
        finally:
            ephe.reopen()
            ephe.set_sid_mode(0)


if __name__ == "__main__":
    if "--snapshot" in sys.argv:
        sys.path.insert(0, sys.argv[-1])
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            value = snapshot()
        print(json.dumps(value, ensure_ascii=True))
    else:
        unittest.main()
