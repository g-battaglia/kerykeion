"""Installed calculation-mode diagnostics checks, not full Python 1:1 acceptance.

Exercises the ``get_calc_mode`` / ``get_network_policy`` surface of the
shared native boundary through the installed wheel: the analytical
selection exposes no LEB leg (``AttributeError`` like a backend without
the channel), while the explicit LEB selection reports the import-time
``KERYKEION_LEB_MODE`` pin when present, or the native ``"leb"`` default
when the Swiss import left it unset, with the sealed/allow network gate
(``"sealed"`` for ``"leb"``, ``"allow"`` for ``"auto"``). Reset preserves
the pin exactly like the source's reset re-pin. ``get_precision_tier``
is served on the LEB selection (per-file native projection) and refused
on the analytical selection, so no value is silently synthesized. No
Python astronomy engine is imported.
"""

import importlib.abc
import sys
import unittest
import os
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


class PublicCalcDiagnosticsTests(unittest.TestCase):
    """Mode and network-policy diagnostics follow the explicit selection."""

    def setUp(self):
        select_real_backend(backend.ephe, analytical=True)

    def tearDown(self):
        select_real_backend(backend.ephe, analytical=True)

    def test_analytical_has_no_leb_diagnostics_channel(self):
        if real_backend() == "swisseph":
            with self.assertRaises(AttributeError):
                backend.ephe.get_calc_mode()
            with self.assertRaises(AttributeError):
                backend.ephe.get_network_policy()
        else:
            self.assertEqual(backend.ephe.get_calc_mode(), "leb")
            self.assertEqual(backend.ephe.get_network_policy(), "sealed")

    @unittest.skipUnless(leb_available(), "needs explicit LEB file")
    def test_precision_tier_served_on_leb_only(self):
        # Per-file tier plumbing is served; full edges live in
        # test_public_ephe_precision_tier.py. The analytical selection
        # keeps the call-level refusal, never a synthesized value.
        if real_backend() == "swisseph":
            with self.assertRaises(AttributeError):
                backend.ephe.get_precision_tier()
        backend.ephe.select_leb(LEB_FILE)
        try:
            self.assertIn(
                backend.ephe.get_precision_tier(), ("base", "medium", "extended")
            )
        finally:
            select_real_backend(backend.ephe, analytical=True)

    @unittest.skipUnless(leb_available(), "needs explicit LEB file")
    def test_leb_reports_pinned_mode_and_sealed_gate(self):
        expected_mode = (os.environ.get("KERYKEION_LEB_MODE") or "leb"
                         if real_backend() == "libephemeris" else "leb")
        backend.ephe.select_leb(LEB_FILE)
        self.assertEqual(backend.ephe.get_calc_mode(), expected_mode)
        self.assertIn(backend.ephe.get_calc_mode(), ("leb", "auto"))
        expected_policy = "sealed" if expected_mode == "leb" else "allow"
        self.assertEqual(backend.ephe.get_network_policy(), expected_policy)

    @unittest.skipUnless(leb_available(), "needs explicit LEB file")
    def test_reset_preserves_pinned_diagnostics(self):
        backend.ephe.select_leb(LEB_FILE)
        before_mode = backend.ephe.get_calc_mode()
        before_policy = backend.ephe.get_network_policy()
        with backend.ephemeris_session():
            pass
        self.assertEqual(backend.ephe.get_calc_mode(), before_mode)
        self.assertEqual(backend.ephe.get_network_policy(), before_policy)

    @unittest.skipUnless(leb_available(), "needs explicit LEB file")
    def test_closed_handle_refuses_diagnostics(self):
        backend.ephe.select_leb(LEB_FILE)
        backend.ephe.close()
        try:
            with self.assertRaises(backend.EpheSessionClosedError):
                backend.ephe.get_calc_mode()
            with self.assertRaises(backend.EpheSessionClosedError):
                backend.ephe.get_network_policy()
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
