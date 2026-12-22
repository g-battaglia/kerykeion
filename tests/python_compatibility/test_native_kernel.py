"""Installed wheel contents and the public subject, chart and SVG pipeline."""

import argparse
import importlib.abc
import importlib.metadata
import os
from pathlib import Path
import sys
import unittest
from xml.etree import ElementTree
from failures import expect_public_failure
from native_cases import birth_input


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """Fail loudly if any path attempts a hidden Python astronomy fallback."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion import AstrologicalSubjectFactory, ChartDataFactory, ChartDrawer, _native  # noqa: E402
from kerykeion.ephemeris_backend import backend  # noqa: E402


LEB_FILE = os.environ.get("KERYKEION_LEB_FILE")
if LEB_FILE is not None:
    LEB_FILE = str(Path(LEB_FILE).resolve())


class NativeSessionTests(unittest.TestCase):
    """Explicit native path, deterministic replay, failure and lifecycle checks."""

    def setUp(self):
        if LEB_FILE is None:
            self.skipTest("requires an explicit installed LEB file")
        self.owner = backend.ephe
        self.owner.select_leb(LEB_FILE)
        self.addCleanup(self.owner.reopen)

    def subject(self, **overrides):
        return AstrologicalSubjectFactory.from_birth_data(**(birth_input() | overrides))

    def test_subject_chart_svg_vertical_path(self):
        subject = self.subject()
        self.assertEqual(subject.julian_day, 2460111.0208333335)
        self.assertEqual(subject.tz_str, "Europe/Rome")
        self.assertTrue(0 <= subject.sun.abs_pos < 360)
        self.assertTrue(0 <= subject.moon.abs_pos < 360)
        chart = ChartDataFactory.create_natal_chart_data(subject)
        self.assertEqual(chart.chart_type, "Natal")
        self.assertEqual(chart.subject, subject)
        document = ElementTree.fromstring(ChartDrawer(chart).generate_svg_string())
        self.assertEqual(document.tag, "{http://www.w3.org/2000/svg}svg")
        self.assertTrue(any(node.tag.endswith("path") for node in document.iter()))

    def test_repeated_public_birth_is_deterministic_for_fixed_civil_input(self):
        subject = self.subject()
        self.assertEqual(self.subject().model_dump(), subject.model_dump())
        changed = self.subject(tz_str="Etc/GMT-1")
        self.assertEqual(changed.julian_day, subject.julian_day + 1 / 24)

    def test_closed_session_refuses_without_reopening(self):
        subject = self.subject()
        identity = self.owner.data_identity()
        self.assertEqual(identity["engine"], "libephemeris")
        self.assertEqual(identity["source"], "leb")
        self.assertEqual(identity["data_path"], str(Path(LEB_FILE).resolve()))
        self.assertTrue(identity["source_is_requested"])
        self.owner.close()
        self.owner.close()
        with expect_public_failure(self, backend.EpheSessionClosedError):
            self.owner.calc_ut(subject.julian_day, self.owner.SUN)
        self.assertTrue(self.owner.is_closed)
        self.owner.reopen()
        self.assertEqual(self.subject().model_dump(), subject.model_dump())
        self.assertEqual(self.owner.data_identity(), identity)


class IndependentKernelTests(unittest.TestCase):
    """Installed extension and scalar checks that need no astronomical data."""

    def test_extension_is_installed_not_a_checkout_import(self):
        self.assertTrue(Path(_native.__file__).resolve().is_relative_to(Path(sys.prefix)))
        self.assertFalse(any(name in sys.modules for name in ("libephemeris", "swisseph", "skyfield")))

    def test_installed_glyph_license_notices_are_present(self):
        distribution = importlib.metadata.distribution("kerykeion")
        files = {str(path): path for path in distribution.files}
        for relative in (
            "LICENSE", "assets/NOTICE", "docs/upstream-NOTICE.txt",
            "assets/licenses/NotoSans-OFL.txt", "assets/licenses/NotoSansSymbols2-OFL.txt",
            "assets/LOCAL-NOTICE.txt", "assets/licenses/SwissEphemeris-LICENSE.txt",
            "assets/licenses/SvgPolish-LICENSE.txt", "assets/licenses/SvgPolish-NOTICE.txt",
        ):
            matches = [path for name, path in files.items() if name.endswith(f"/licenses/{relative}")]
            self.assertEqual(len(matches), 1, relative)
            self.assertTrue(distribution.locate_file(matches[0]).read_text())

    def test_missing_image_preserves_the_public_engine_selection(self):
        before = backend.ephe.selected_backend
        with expect_public_failure(self, _native.NativeCalculationError):
            backend.ephe.select_leb("/nonexistent/kerykeion/explicit-input.leb2")
        self.assertEqual(backend.ephe.selected_backend, before)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--leb-file", type=Path, required=True)
    args, rest = parser.parse_known_args()
    LEB_FILE = str(args.leb_file.resolve(strict=True))
    unittest.main(argv=[sys.argv[0], *rest])
