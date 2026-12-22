"""Public argument admission and native result for fixstar2_ut."""

import inspect
import unittest
from unittest.mock import patch

from kerykeion.ephemeris_backend import backend

DAY = 2451545.0


class PublicFixstar2UtInvocationTests(unittest.TestCase):
    @property
    def place(self):
        return backend.ephe.fixstar2_ut

    def test_selected_missing_default_and_operand_errors(self):
        signature = inspect.signature(self.place)
        self.assertEqual(list(signature.parameters), ["star", "tjdut", "flags"])
        self.assertEqual(signature.parameters["flags"].default, 2)
        for args, kwargs in (
            ((), {}), (("Spica",), {}), (("Spica", DAY), {"star": "Spica"}),
            ((None, DAY), {}), (("Spica", None), {}), (("Spica", DAY), {"flags": 0.5}),
        ):
            with self.subTest(args=args, kwargs=kwargs), self.assertRaises(TypeError):
                self.place(*args, **kwargs)

    def test_original_full_native_tuple_and_refusal(self):
        place = self.place("Spica", DAY)
        self.assertIs(type(place), tuple)
        self.assertEqual(len(place), 3)
        words, name, flags = place
        self.assertIs(type(words), tuple)
        self.assertEqual(len(words), 6)
        self.assertTrue(all(type(word) is float for word in words))
        self.assertIs(type(name), str)
        self.assertTrue(name)
        self.assertIs(type(flags), int)
        backend.ephe.close()
        self.addCleanup(backend.ephe.reopen)
        with self.assertRaises(backend.EpheSessionClosedError):
            self.place("Spica", DAY)

    def test_original_real_callback_error_keeps_identity_and_notes(self):
        failure = RuntimeError("original day refusal")
        note = "original day note"
        failure.add_note(note)

        class Refuse:
            def __float__(self):
                raise failure

        with self.assertRaises(RuntimeError) as caught:
            self.place("Spica", Refuse())
        self.assertIs(caught.exception, failure)
        self.assertEqual(failure.__notes__[0], note)

    def test_selected_default_masks_and_ut_native_route(self):
        with patch.object(backend.ephe, "fixstar2", side_effect=AssertionError("other clock used")):
            expected = self.place("Spica", DAY, 2)
            self.assertEqual(self.place("Spica", DAY), expected)
            self.assertEqual(self.place(star="Spica", tjdut=DAY, flags=2), expected)
            moving = self.place("Spica", DAY, 258)
        self.assertEqual(expected[0][3:], (0.0, 0.0, 0.0))
        self.assertTrue(any(word != 0.0 for word in moving[0][3:]))


if __name__ == "__main__":
    unittest.main()
