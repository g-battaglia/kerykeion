"""Public argument admission and catalog errors for fixstar_mag."""

import inspect
import unittest

from kerykeion.ephemeris_backend import backend


class PublicFixstarMagInvocationTests(unittest.TestCase):
    @property
    def magnitude(self):
        return backend.ephe.fixstar_mag

    def test_free_required_and_duplicate_binding(self):
        self.assertEqual(list(inspect.signature(self.magnitude).parameters), ["star"])
        for args, kwargs in (((), {}), (("Spica",), {"star": "Spica"})):
            with self.subTest(args=args, kwargs=kwargs), self.assertRaises(TypeError):
                self.magnitude(*args, **kwargs)
        self.assertEqual(self.magnitude(star="Spica"), self.magnitude("Spica"))

    def test_c_count_precedes_query_protocols(self):
        # On a closed Swiss handle, either call would fail with a lifecycle
        # error if it reached the owner. Lib's catalog lookup is owner-free.
        backend.ephe.close()
        self.addCleanup(backend.ephe.reopen)
        for args, kwargs in ((("Spica", 0), {}), ((None,), {"bad": 0})):
            with self.subTest(args=args, kwargs=kwargs), self.assertRaises(TypeError):
                self.magnitude(*args, **kwargs)

    def test_c_utf8_and_nul_errors_have_no_transport_notes(self):
        for value in (None, b"Spica", ["Spica"]):
            with self.subTest(value=value), self.assertRaises(TypeError):
                self.magnitude(value)
        with self.assertRaises(UnicodeEncodeError):
            self.magnitude("\ud800")
        if backend.BACKEND_NAME == "swisseph":
            with self.assertRaisesRegex(ValueError, "^embedded null character$"):
                self.magnitude("Spica\0")
        else:
            with self.assertRaises(backend.StarNotFoundError) as caught:
                self.magnitude("Spica\0")
            self.assertEqual(caught.exception.star_id, "Spica\0")

    def test_c_original_text_skips_leb_iteration_and_preserves_native_identity(self):
        class Text(str):
            def __iter__(self):
                raise AssertionError("string iteration during catalog lookup")

        self.assertEqual(self.magnitude(Text("Spica")), self.magnitude("Spica"))

    def test_leb_original_format_callback_precedes_even_successful_lookup(self):
        class Text(str):
            def __str__(self):
                raise AssertionError("string formatting during catalog lookup")

        self.assertEqual(self.magnitude(Text("Spica")), self.magnitude("Spica"))

    def test_leb_actual_catalog_miss_has_no_transport_chain(self):
        query = "missing magnitude witness"
        with self.assertRaises(backend.Error) as caught:
            self.magnitude(query)
        error = caught.exception
        self.assertIsNone(error.__context__)
        self.assertIsNone(error.__cause__)
        self.assertFalse(error.__suppress_context__)
        if backend.BACKEND_NAME == "libephemeris":
            self.assertIs(type(error), backend.StarNotFoundError)
            self.assertEqual(error.star_id, query)
            self.assertEqual(error.search_type, "name")
            self.assertEqual(str(error), f"fixed star not found: {query!r} (search type 'name')")
        else:
            self.assertIs(type(error), backend.Error)
            self.assertIn("swisseph.fixstar_mag:", str(error))
            self.assertIn("star missing magnitude witness not found", str(error))


if __name__ == "__main__":
    unittest.main()
