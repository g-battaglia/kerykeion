"""Exercise metre conversion and observer retention through the selected native owner."""

import struct
import unittest

from kerykeion.ephemeris_backend import backend


class HeightAdmission(unittest.TestCase):
    def setUp(self):
        backend.reset_ephemeris_session()
        self.addCleanup(backend.reset_ephemeris_session)

    def moon_position(self):
        """Read all six topocentric words and returned flags without storing a fixture."""
        ephe = backend.ephe
        values, flags = ephe.calc_ut(2460111.0208333335, 1, 258 | ephe.FLG_TOPOCTR)
        return struct.pack("!6d", *values), flags

    def test_both_helpers_require_native_entry(self):
        """Exercise successful and failing scalar conversion on the same public setter."""
        ephe = backend.ephe
        failure = RuntimeError("invalid metre input")
        failure.add_note("caller note")
        calls = []

        class Height:
            def __float__(self):
                calls.append("height")
                return 7.0

        class Refuse:
            def __float__(self):
                calls.append("rejected")
                raise failure

        self.assertIsNone(ephe.set_topo(12.5, 41.9, 7.0))
        expected = self.moon_position()
        ephe.set_topo(12.5, 41.9, 100.0)
        self.assertNotEqual(self.moon_position(), expected)
        self.assertIsNone(ephe.set_topo(12.5, 41.9, Height()))
        self.assertEqual(self.moon_position(), expected)
        with self.assertRaises(RuntimeError) as caught:
            ephe.set_topo(-74.0, 40.7, Refuse())
        self.assertIs(caught.exception, failure)
        self.assertEqual(calls, ["height", "rejected"])
        notes = ["caller note"]
        if backend.BACKEND_NAME == "libephemeris":
            notes.append("while processing 'alt'")
        self.assertEqual(failure.__notes__, notes)
        self.assertEqual(self.moon_position(), expected)

    def test_numeric_and_original_cast_exception(self):
        """Both SDKs accept numeric scalars and reject non-numbers before replacing the site."""
        import numpy

        ephe = backend.ephe
        ephe.set_topo(12.5, 41.9, 7.0)
        expected = self.moon_position()
        for value in (numpy.int32(7), numpy.float32(7)):
            with self.subTest(scalar=type(value).__name__):
                ephe.set_topo(12.5, 41.9, -20.0)
                self.assertNotEqual(self.moon_position(), expected)
                self.assertIsNone(ephe.set_topo(12.5, 41.9, value))
                self.assertEqual(self.moon_position(), expected)

        notes = ["while processing 'alt'"] if backend.BACKEND_NAME == "libephemeris" else []
        for value in ("7", None, object()):
            with self.subTest(scalar=type(value).__name__):
                with self.assertRaises(TypeError) as caught:
                    ephe.set_topo(-74.0, 40.7, value)
                self.assertIs(type(caught.exception), TypeError)
                self.assertEqual(caught.exception.args, (f"must be real number, not {type(value).__name__}",))
                self.assertEqual(getattr(caught.exception, "__notes__", []), notes)
                self.assertEqual(self.moon_position(), expected)
