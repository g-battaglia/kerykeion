"""Native body declarations expose existing operations and patchable lookups."""

import unittest

from kerykeion.ephemeris_backend import backend


class PublicNutation(unittest.TestCase):
    def test_asteroid_offset_declaration_is_current_and_patchable(self):
        from unittest.mock import patch

        # Consumed native Swiss b758449 src/constants.rs declares this offset.
        self.assertEqual(backend.ephe.AST_OFFSET, 10000)
        self.assertIn("AST_OFFSET", dir(backend.ephe))
        with patch.object(backend.ephe, "AST_OFFSET", 12345):
            self.assertEqual(backend.ephe.AST_OFFSET, 12345)
        self.assertEqual(backend.ephe.AST_OFFSET, 10000)

    def test_source_pseudo_body_declaration_and_six_word_tuple(self):
        self.assertEqual(backend.ephe.ECL_NUT, -1)
        with backend.ephemeris_session():
            for jd in (2451545.0, 2460111.0208333335):
                for flags in (0, 2, 258, 64):
                    by_name = backend.ephe.calc_ut(jd, backend.ephe.ECL_NUT, flags)
                    by_number = backend.ephe.calc_ut(jd, -1, flags)
                    self.assertIsInstance(by_name, tuple)
                    self.assertEqual(len(by_name[0]), 6)
                    self.assertEqual(by_name, by_number)
                    self.assertIsInstance(by_name[1], int)
