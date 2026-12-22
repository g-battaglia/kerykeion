"""Source-compatible house-system metadata without a calculation owner."""

import importlib.abc
import inspect
import sys
import unittest


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from compatibility_paths import LEB_FILE, real_backend
from failures import assert_raises_public  # noqa: E402
from kerykeion.ephemeris_backend import backend  # noqa: E402


class PublicHouseNameTests(unittest.TestCase):
    def setUp(self):
        backend.ephe.select_leb(str(LEB_FILE))

    def tearDown(self):
        backend.ephe.reopen()

    def test_signature_and_native_metadata_for_all_source_selectors(self):
        self.assertEqual(list(inspect.signature(backend.ephe.house_name).parameters), ["hsys"])
        for code in "PKORCEAWMBTUGVXHFSLQNYDIiJ":
            with self.subTest(code=code):
                name = backend.ephe.house_name(ord(code))
                self.assertIs(type(name), str)
                self.assertTrue(name)
                self.assertEqual(name, backend.ephe.house_name(code))
                self.assertEqual(name, backend.ephe.house_name(code.encode("ascii")))
                if code != "I":
                    self.assertEqual(name, backend.ephe.house_name(code.lower()))
        self.assertNotEqual(backend.ephe.house_name("I"), backend.ephe.house_name("i"))

    def test_case_aliases_unknown_and_unicode_are_not_guessed(self):
        for code in "PKORCEAWMBTUVXHFSLQNYDJ":
            self.assertEqual(backend.ephe.house_name(code.lower()), backend.ephe.house_name(code))
        self.assertEqual(backend.ephe.house_name("g"), backend.ephe.house_name("G"))
        self.assertEqual(backend.ephe.house_name("E"), backend.ephe.house_name("A"))
        for value in (-1, 0, 55296, "?", "ß", "ſ", b"\xff"):
            self.assertEqual(backend.ephe.house_name(value), "")
        for value, kind in ((2**80, OverflowError), ("\ud800", UnicodeEncodeError)):
            with self.subTest(value=ascii(value)):
                assert_raises_public(kind, lambda: backend.ephe.house_name(value))

    def test_invalid_length_and_type_raise_type_error(self):
        for value in ("", b"PP", None, 1.5):
            with self.subTest(value=value):
                assert_raises_public(TypeError, lambda: backend.ephe.house_name(value))

    def test_closed_owner_still_serves_house_metadata(self):
        backend.ephe.close()
        self.assertEqual(backend.ephe.house_name(80), "Placidus")
        self.assertEqual(backend.ephe.house_name(b"k"), "Koch")
        self.assertTrue(backend.ephe.is_closed)
        backend.ephe.reopen()


    @unittest.skipUnless(backend.BACKEND_NAME == "swisseph", "requires native Swiss")
    def test_selected_swiss_requires_one_byte(self):
        backend.ephe.select_analytical()
        for value in (80, "P", None, b"PP"):
            with self.subTest(value=value):
                assert_raises_public(TypeError, lambda: backend.ephe.house_name(value))
        self.assertEqual(backend.ephe.house_name(hsys=b"P"), "Placidus")
        backend.ephe.close()
        self.assertEqual(backend.ephe.house_name(hsys=b"P"), "Placidus")
        backend.ephe.reopen()

    def test_selected_metadata_binding_retains_source_count_and_names(self):
        if real_backend() == "swisseph":
            backend.ephe.select_analytical()
        assert_raises_public(TypeError, backend.ephe.house_name)
        assert_raises_public(TypeError, lambda: backend.ephe.house_name(b"P", bad=1))


if __name__ == "__main__":
    unittest.main()
