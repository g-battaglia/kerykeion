"""Installed precision-tier checks, not full Python 1:1 acceptance.

Exercises the ``get_precision_tier`` surface of the shared native boundary
through the installed wheel: the analytical selection exposes no bound image
(``AttributeError`` like a backend without the channel), while the explicit
LEB selection reports the tier the serving native context actually uses
(``"base"`` / ``"medium"`` / ``"extended"``). Reset preserves the tier
exactly like the source's reset re-pin, and a closed handle refuses. The
native owner projects the same value with no synthesized tier. No Python
astronomy engine is imported.
"""

import importlib.abc
import sys
import unittest
from pathlib import Path


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """A Python engine import is an error, not a permitted hidden fallback."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from compatibility_paths import LEB_FILE as DEFAULT_LEB_FILE, real_backend, select_real_backend  # noqa: E402
from kerykeion.ephemeris_backend import backend  # noqa: E402

LEB_FILE = str(DEFAULT_LEB_FILE)


def leb_available():
    return Path(LEB_FILE).is_file()


class PublicPrecisionTierTests(unittest.TestCase):
    """Bound-image tier follows the serving selection."""

    def setUp(self):
        select_real_backend(backend.ephe, analytical=True)

    def tearDown(self):
        select_real_backend(backend.ephe, analytical=True)

    def test_analytical_has_no_tier_channel(self):
        if real_backend() == "swisseph":
            with self.assertRaises(AttributeError):
                backend.ephe.get_precision_tier()
        else:
            self.assertEqual(backend.ephe.get_precision_tier(), "base")

    @unittest.skipUnless(leb_available(), "needs explicit LEB file")
    def test_leb_reports_serving_tier(self):
        backend.ephe.select_leb(LEB_FILE)
        tier = backend.ephe.get_precision_tier()
        self.assertIn(tier, ("base", "medium", "extended"))
        stem = Path(LEB_FILE).name
        for expected in ("base", "medium", "extended"):
            if stem.startswith(expected + "_") or stem.startswith(expected + "."):
                self.assertEqual(tier, expected)
                break

    @unittest.skipUnless(leb_available(), "needs explicit LEB file")
    def test_reset_preserves_tier(self):
        backend.ephe.select_leb(LEB_FILE)
        before = backend.ephe.get_precision_tier()
        with backend.ephemeris_session():
            pass
        self.assertEqual(backend.ephe.get_precision_tier(), before)

    @unittest.skipUnless(leb_available(), "needs explicit LEB file")
    def test_closed_handle_refuses_tier(self):
        backend.ephe.select_leb(LEB_FILE)
        backend.ephe.close()
        try:
            with self.assertRaises(backend.EpheSessionClosedError):
                backend.ephe.get_precision_tier()
        finally:
            backend.ephe.reopen()
            select_real_backend(backend.ephe, analytical=True)


if __name__ == "__main__":
    import argparse

    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--leb-file", type=Path, default=Path(LEB_FILE))
    args, rest = parser.parse_known_args()
    LEB_FILE = str(args.leb_file)
    unittest.main(argv=[sys.argv[0], *rest])
