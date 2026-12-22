"""Installed public mundane-utils checks, not full Python 1:1 acceptance.

Exercises the importable ``kerykeion.mundane_aspects.utils`` scan engine
through the installed wheel: module presence (absent before this slice),
single-implementation identity with the factory's engine, backend-free
fast paths and the oversized-range refusal, plus end-to-end agreement
between a direct engine scan and ``MundaneAspectFactory`` over the shared
per-call boundary. No Python astronomy engine is imported; the analytical
selection is explicitly labeled, not default LibEphemeris parity.
"""

import argparse
import importlib
import importlib.abc
import os
import inspect
import sys
from dataclasses import is_dataclass
from datetime import datetime
from pathlib import Path
import unittest


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """A Python engine import is an error, not a permitted hidden fallback."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
import kerykeion  # noqa: E402
from kerykeion import MundaneAspectFactory  # noqa: E402
from kerykeion.ephemeris_backend import backend  # noqa: E402
from kerykeion.mundane_aspects import utils as mundane_utils  # noqa: E402
from kerykeion.mundane_aspects import factory as mundane_factory  # noqa: E402
from kerykeion.mundane_aspects.utils import scan_mundane_aspects  # noqa: E402
from kerykeion.settings.config_constants import POINT_NUMBER_MAP  # noqa: E402
from kerykeion.utilities import datetime_to_julian  # noqa: E402

LEB_FILE = os.environ.get("KERYKEION_LEB_FILE", str(Path.home() / ".libephemeris/leb/base_core.leb2"))
BASE_IFLAG = backend.ephe.FLG_SWIEPH | backend.ephe.FLG_SPEED


def leb_available():
    return Path(LEB_FILE).is_file()


class PublicMundaneUtilsTests(unittest.TestCase):
    """The utils scan engine as an importable, shared implementation."""

    def setUp(self):
        backend.ephe.select_swiss()

    def tearDown(self):
        backend.ephe.select_swiss()

    def test_utils_module_surface(self):
        module = importlib.import_module("kerykeion.mundane_aspects.utils")
        self.assertIs(module, mundane_utils)
        self.assertTrue(callable(module.scan_mundane_aspects))
        self.assertTrue(is_dataclass(module.MundaneAspectEvent))
        parameters = inspect.signature(module.scan_mundane_aspects).parameters
        self.assertEqual(tuple(parameters), ("start_jd", "end_jd", "bodies", "aspects", "iflag"))
        for parameter in parameters.values():
            self.assertEqual(parameter.kind, inspect.Parameter.POSITIONAL_OR_KEYWORD)
            self.assertIs(parameter.default, inspect.Parameter.empty)

    def test_single_shared_implementation(self):
        # The factory must consume the utils engine, not a vendored fork:
        # both module attributes are the same function object.
        self.assertIs(mundane_factory.scan_mundane_aspects, scan_mundane_aspects)
        self.assertIs(mundane_factory.MundaneAspectEvent, mundane_utils.MundaneAspectEvent)


    def test_empty_fast_paths_need_no_backend(self):
        bodies = [("Sun", POINT_NUMBER_MAP["Sun"]), ("Saturn", POINT_NUMBER_MAP["Saturn"])]
        aspects = [("conjunction", 0.0)]
        # Inverted range, single body and empty aspects scan nothing.
        self.assertEqual(scan_mundane_aspects(2.0, 1.0, bodies, aspects, BASE_IFLAG), [])
        self.assertEqual(scan_mundane_aspects(1.0, 2.0, bodies[:1], aspects, BASE_IFLAG), [])
        self.assertEqual(scan_mundane_aspects(1.0, 2.0, bodies, [], BASE_IFLAG), [])

    def test_oversized_range_refuses(self):
        bodies = [("Sun", POINT_NUMBER_MAP["Sun"]), ("Saturn", POINT_NUMBER_MAP["Saturn"])]
        with self.assertRaises(ValueError) as ctx:
            scan_mundane_aspects(0.0, 1_000_000.0, bodies, [("conjunction", 0.0)], BASE_IFLAG)
        self.assertIn("too large", str(ctx.exception))

    def test_engine_agrees_with_factory(self):
        start_jd = datetime_to_julian(datetime(2020, 12, 1))
        end_jd = datetime_to_julian(datetime(2020, 12, 31))
        bodies = [
            ("Jupiter", POINT_NUMBER_MAP["Jupiter"]),
            ("Saturn", POINT_NUMBER_MAP["Saturn"]),
        ]
        with backend.ephemeris_session() as iflag:
            events = scan_mundane_aspects(start_jd, end_jd, bodies, [("conjunction", 0.0)], iflag)
        # The December-2020 great conjunction, found by the engine directly.
        self.assertEqual(len(events), 1)
        event = events[0]
        self.assertIsInstance(event, mundane_utils.MundaneAspectEvent)
        self.assertEqual((event.point_a, event.point_b, event.aspect, event.degrees),
                         ("Jupiter", "Saturn", "conjunction", 0.0))
        jd = event.julian_day
        self.assertTrue(start_jd <= jd <= end_jd)
        result = MundaneAspectFactory.from_julian_day(
            start_jd, end_jd, points=["Jupiter", "Saturn"], aspects=["conjunction"]
        )
        self.assertEqual(len(result.aspects), 1)
        # Same instant through both entry points: one engine, no fork.
        self.assertEqual(result.aspects[0].julian_day, jd)

    @unittest.skipUnless(leb_available(), "explicit LEB file required")
    def test_engine_serves_explicit_leb(self):
        backend.ephe.select_leb(LEB_FILE)
        try:
            start_jd = datetime_to_julian(datetime(2020, 12, 1))
            end_jd = datetime_to_julian(datetime(2020, 12, 31))
            bodies = [
                ("Jupiter", POINT_NUMBER_MAP["Jupiter"]),
                ("Saturn", POINT_NUMBER_MAP["Saturn"]),
            ]
            with backend.ephemeris_session() as iflag:
                events = scan_mundane_aspects(start_jd, end_jd, bodies, [("conjunction", 0.0)], iflag)
            self.assertEqual(len(events), 1)
        finally:
            backend.ephe.select_swiss()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--leb-file", type=Path, default=Path(LEB_FILE))
    args, rest = parser.parse_known_args()
    LEB_FILE = str(args.leb_file)
    unittest.main(argv=[sys.argv[0], *rest])
