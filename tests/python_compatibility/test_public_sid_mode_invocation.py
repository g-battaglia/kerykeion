"""Public mode binding, defining epochs and callback refusal identity."""

import importlib.abc
import os
from pathlib import Path
import sys
import unittest
import warnings


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(fullname)


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion.ephemeris_backend import backend  # noqa: E402

DATA = Path(os.environ.get("KERYKEION_LEB_FILE", Path.home() / ".libephemeris/leb/base_core.leb2"))


class PublicSidModeInvocationTests(unittest.TestCase):
    def setUp(self):
        if backend.BACKEND_NAME == "libephemeris":
            backend.ephe.select_leb(str(DATA))
        else:
            backend.ephe.select_analytical()
        backend.reset_ephemeris_session()

    def test_selected_missing_mode_error(self):
        with self.assertRaisesRegex(TypeError, "missing .*'mode'") as caught:
            backend.ephe.set_sid_mode()
        self.assertIsNone(caught.exception.__context__)

    def test_swiss_eager_epoch_callback_before_unknown_keyword(self):
        backend.ephe.set_sid_mode(1)
        failure = RuntimeError("original epoch refusal")
        failure.add_note("original epoch note")
        calls = []

        class Refuse:
            def __float__(self):
                calls.append("epoch")
                raise failure

        with self.assertRaises(RuntimeError) as caught:
            backend.ephe.set_sid_mode(0, t0=Refuse())
        self.assertIs(caught.exception, failure)
        self.assertEqual(calls, ["epoch"])
        notes = ["original epoch note"]
        if backend.BACKEND_NAME == "libephemeris":
            notes.append("while processing 't0'")
        self.assertEqual(failure.__notes__, notes)
        with self.assertRaises(TypeError):
            backend.ephe.set_sid_mode(0, bad=0)
        self.assertEqual(backend.ephe.get_sid_mode(True), (1, 0.0, 0.0))

    def test_leb_unused_epoch_retains_original_object(self):
        backend.ephe.set_sid_mode(mode=1, t0=123.25, ayan_t0=-0.5)
        self.assertEqual(backend.ephe.get_sid_mode(True), (1, 123.25, -0.5))
        for args in ((0, object(), 0.0), (0, 0.0, None)):
            with self.assertRaises(TypeError):
                backend.ephe.set_sid_mode(*args)
            self.assertEqual(backend.ephe.get_sid_mode(True), (1, 123.25, -0.5))

    def test_swiss_integer_mask_keeps_native_bits_without_leb_warning(self):
        with warnings.catch_warnings(record=True) as emitted:
            warnings.simplefilter("always")
            self.assertIsNone(backend.ephe.set_sid_mode(65536, 2451545.0, 24.0))
        mode, epoch, offset = backend.ephe.get_sid_mode(True)
        self.assertEqual((epoch, offset), (2451545.0, 24.0))
        if backend.BACKEND_NAME == "swisseph":
            self.assertEqual(emitted, [])
            self.assertEqual(mode, 65536)
        else:
            self.assertEqual(mode, 0)
            self.assertEqual([(warning.category, str(warning.message)) for warning in emitted], [
                (UserWarning, "SIDBIT projection flags 0x10000 are not supported in this version and were ignored"),
            ])

    def test_swiss_float_mode_refuses_before_mutation(self):
        backend.ephe.set_sid_mode(1)
        with self.assertRaisesRegex(TypeError, "'float' object cannot be interpreted as an integer"):
            backend.ephe.set_sid_mode(0.5)
        self.assertEqual(backend.ephe.get_sid_mode(True), (1, 0.0, 0.0))


if __name__ == "__main__":
    unittest.main()
