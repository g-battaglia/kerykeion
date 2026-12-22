"""Pure raw angular geometry against the selected reference engine.

Only finite manual angular inputs are retained. Exact results, shapes and
signed-zero observations stay in the two isolated child processes' RAM.
"""

import contextlib
import io
import json
import math
import os
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from compatibility_paths import select_real_backend
from installed_charts_support import differential


def typed(value):
    if type(value) is float:
        return ["float", value.hex()]
    if type(value) is int:
        return ["int", value]
    if type(value) is tuple:
        return ["tuple", [typed(item) for item in value]]
    raise AssertionError("unexpected raw geometry result type: " + type(value).__name__)


def snapshot():
    from kerykeion.ephemeris_backend import backend

    ephe = backend.ephe
    result = {}
    scalar_inputs = (-720.5, -360.0, -180.0, -math.tau, -1e-12, -1e-14, -0.0,
                     0.0, 1e-14, 1e-12, math.pi, math.tau, 180.0, 360.0, 721.25)
    for name in ("degnorm", "radnorm"):
        for value in scalar_inputs:
            returned = getattr(ephe, name)(value)
            assert type(returned) is float
            result[name + "/" + repr(value)] = typed(returned)
    pairs = ((0.0, 0.0), (-0.0, 0.0), (359.0, 1.0), (1.0, 359.0),
             (0.0, 180.0), (180.0, 0.0), (-180.0, 180.0),
             (-721.25, 720.5), (-1e-14, 0.0), (math.pi, 0.0),
             (0.0, math.pi), (math.tau, 0.0))
    for name in ("rad_midp", "deg_midp", "difdegn", "difdeg2n", "difrad2n"):
        for first, second in pairs:
            returned = getattr(ephe, name)(first, second)
            assert type(returned) is float
            result[name + "/" + repr((first, second))] = typed(returned)

    for degree in (-450.0, -30.5, -0.0, 0.0, 12.345678, 29.99999, 45.5, 359.99999, 450.0):
        for flags in (0, 1, 2, 4, 8, 16, 32, 8 | 4, 8 | 4 | 16, 1024, 1024 | 1, -1):
            returned = ephe.split_deg(degree, flags)
            assert type(returned) is tuple
            assert tuple(type(word) for word in returned) == (int, int, int, float, int)
            result["split/" + repr((degree, flags))] = typed(returned)

    coordinates = ((0.0, 0.0, 1.0), (123.5, -42.25, 1.25),
                   (359.999, 89.999, 0.5), (90.0, 90.0, 1.0),
                   (12.0, 25.0, 0.0), (190.0, -55.0, -2.0))
    for index, coord in enumerate(coordinates):
        for eps in (-23.4392911, 0.0, 23.4392911):
            returned = ephe.cotrans(coord, eps)
            assert type(returned) is tuple and len(returned) == 3
            assert all(type(word) is float for word in returned)
            result["cotrans/" + repr((index, eps))] = typed(returned)
    rates = ((0.0, 0.0, 1.0, 1.0, 0.0, 0.0),
             (123.5, -42.25, 1.25, -0.75, 0.125, 0.01),
             (359.999, 89.999, 0.5, 0.01, -0.02, -0.5),
             (12.0, 25.0, 0.0, 0.0, 0.0, 1.0))
    for index, coord in enumerate(rates):
        for eps in (-23.4392911, 0.0, 23.4392911):
            returned = ephe.cotrans_sp(coord, eps)
            assert type(returned) is tuple and len(returned) == 6
            assert all(type(word) is float for word in returned)
            result["cotrans_sp/" + repr((index, eps))] = typed(returned)

    # Source's Swiss C wrapper requires an explicit roundflag even in keywords.
    for name, kwargs in (
        ("degnorm", {"x": -10.0}), ("radnorm", {"x": -1.0}),
        ("rad_midp", {"x": 0.0, "y": 1.0}),
        ("deg_midp", {"x1": 359.0, "x2": 1.0}),
        ("difdegn", {"p1": 10.0, "p2": 20.0}),
        ("difdeg2n", {"p1": 10.0, "p2": 20.0}),
        ("difrad2n", {"p1": 1.0, "p2": 2.0}),
        ("cotrans", {"coord": coordinates[1], "eps": 23.4392911}),
        ("split_deg", {"degree": 45.5, "roundflag": 0}),
    ):
        result["keywords/" + name] = typed(getattr(ephe, name)(**kwargs))

    # Direct C-wrapper admission text/classes are outside the typed compatibility contract. Ordinary invalid
    # shapes/types must still reject with a nonempty diagnostic on both sides.
    for name, args in (("degnorm", ("bad",)), ("rad_midp", (None, 1.0)),
                       ("split_deg", (45.0, "bad")), ("cotrans", ((1.0, 2.0), 23.0)),
                       ("cotrans_sp", ((1.0, 2.0, 3.0), 23.0))):
        try:
            getattr(ephe, name)(*args)
        except Exception as error:
            assert str(error), "raw argument rejection needs a clear diagnostic"
            result["invalid/" + name] = True
        else:
            raise AssertionError("invalid raw argument was accepted: " + name)

    # These pure helpers remain independent of files and an open native owner.
    ephe.close()
    for name, args in (("degnorm", (-10.0,)), ("radnorm", (-1.0,)),
                       ("rad_midp", (0.0, 1.0)), ("deg_midp", (359.0, 1.0)),
                       ("difdegn", (10.0, 20.0)), ("difdeg2n", (10.0, 20.0)),
                       ("difrad2n", (1.0, 2.0)), ("split_deg", (45.5, 8)),
                       ("cotrans", (coordinates[1], 23.4392911)),
                       ("cotrans_sp", (rates[1], 23.4392911))):
        result["closed/" + name] = typed(getattr(ephe, name)(*args))
    return result


class EpheGeometryDifferential(unittest.TestCase):
    def test_public_raw_geometry_matches_swiss_source(self):
        differential(self, Path(__file__))

    def test_native_split_default_is_the_explicit_zero_flag(self):
        from kerykeion.ephemeris_backend import backend
        select_real_backend(backend.ephe)
        self.assertEqual(backend.ephe.split_deg(45.5), backend.ephe.split_deg(45.5, 0))

    def test_swiss_angle_conversion_retains_the_admitted_engine(self):
        from kerykeion.ephemeris_backend.backend import ephe

        ephe.select_analytical()
        value = 1e-14
        expected = typed(ephe.difdegn(value, 0.0))
        leb_file = os.environ["KERYKEION_LEB_FILE"]

        class SelectLibDuringConversion:
            def __init__(self):
                self.calls = 0

            def __float__(self):
                self.calls += 1
                ephe.select_leb(leb_file)
                return value

        operand = SelectLibDuringConversion()
        try:
            result = ephe.difdegn(operand, 0.0)
            self.assertEqual(operand.calls, 1)
            self.assertEqual(typed(result), expected)
            self.assertEqual(ephe.selected_backend, "leb")
            self.assertNotEqual(typed(ephe.difdegn(value, 0.0)), expected)
        finally:
            ephe.select_analytical()


if __name__ == "__main__":
    if "--snapshot" in sys.argv:
        library = Path(sys.argv[-1]).resolve()
        sys.path.insert(0, str(library))
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            value = snapshot()
        print(json.dumps(value, ensure_ascii=True))
    else:
        unittest.main()
