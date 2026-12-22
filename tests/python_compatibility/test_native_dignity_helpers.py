"""Typed essential-dignity boundary and ordinary public result shape."""
import unittest
from unittest.mock import patch

from kerykeion import _native
from kerykeion.dignities import factory


class NativeDignityHelpersTests(unittest.TestCase):
    def test_calculate_requires_native(self):
        with patch.object(_native, "dignity_calculate", side_effect=RuntimeError("native path")):
            with self.assertRaisesRegex(RuntimeError, "native path"):
                factory.calculate_essential_dignity("Mars", "Ari", "Fire", 1.0, True)

    def test_public_fields_order_and_nonclassical_empty_reading(self):
        expected = ["decan_number", "decan_ruler", "term_ruler", "essential_dignity", "dignity_score"]
        for planet in ("Mars", "Uranus"):
            value = factory.calculate_essential_dignity(planet, "Ari", "Fire", 1.0, True)
            self.assertEqual(list(value), expected)
            if planet == "Uranus":
                self.assertEqual(list(value.values()), [None] * 5)
            else:
                self.assertIs(type(value["decan_number"]), int)
                self.assertIs(type(value["dignity_score"]), int)

    def test_nonfinite_classical_positions_have_clear_errors(self):
        for position in (float("nan"), float("inf"), float("-inf")):
            with self.subTest(position=position), self.assertRaisesRegex(Exception, "cannot convert float"):
                factory.calculate_essential_dignity("Mars", "Ari", "Fire", position, True)


if __name__ == "__main__":
    unittest.main()
