"""Public node/apse calls through the selected native owner."""
import inspect
import unittest
import warnings

from compatibility_paths import EPHE_DIR, real_backend
from utc_sdk_support import DATA, backend


class NodeInvocationChecks:
    def setUp(self):
        self.lib = real_backend() == "libephemeris"
        if self.lib:
            backend.ephe.select_leb(DATA)
        else:
            backend.ephe.select_swiss()
            backend.ephe.set_ephe_path(EPHE_DIR)
        self.addCleanup(backend.ephe.reopen)
        self.operation = getattr(backend.ephe, self.operation_name)

    def test_selected_missing_default_and_ordered_errors(self):
        with self.assertRaises(TypeError) as caught:
            self.operation()
        message = (
            f"{self.operation_name}() missing 2 required positional arguments: '{self.day_name}' and 'planet'"
            if self.lib else f"function missing required argument '{self.day_name}' (pos 1)"
        )
        self.assertEqual(str(caught.exception), message)
        self.assertEqual(vars(caught.exception), {})
        with self.assertRaises(TypeError) as caught:
            self.operation(None, None, method=None, flags=None)
        self.assertEqual(str(caught.exception), "must be real number, not NoneType")
        self.assertEqual(vars(caught.exception),
                         {"__notes__": [f"while processing '{self.day_name}'"]} if self.lib else {})
        self.assertEqual(
            self.operation(2451545, 1),
            self.operation(**{self.day_name: 2451545, "planet": 1, "method": 1, "flags": 258}),
        )

    def test_original_full_native_tuple_and_refusal(self):
        self.assertTrue(inspect.isbuiltin(self.operation))
        result = self.operation(2451545, 1)
        self.assertIs(type(result), tuple)
        self.assertEqual(len(result), 4)
        for row in result:
            self.assertIs(type(row), tuple)
            self.assertEqual(len(row), 6)
            self.assertTrue(all(type(word) is float for word in row))
        backend.ephe.close()
        with self.assertRaises(backend.EpheSessionClosedError):
            self.operation(2451545, 1)
        backend.ephe.reopen()
        self.assertEqual(self.operation(2451545, 1), result)
        if not self.lib and self.day_name == "tjdet":
            backend.ephe.select_analytical()
            self.assertEqual(tuple(map(len, self.operation(2451545, 3, 1, 4))), (6, 6, 6, 6))
            with self.assertRaises(backend.Error) as caught:
                self.operation(2451545, 10, flags=260)
            self.assertEqual(str(caught.exception),
                             "swisseph.nod_aps: nodes/apsides for planet    10 are not implemented")

    def test_leb_none_time_warnings_and_operand_precedence(self):
        for flags in (258, None):
            with self.subTest(flags=flags), warnings.catch_warnings(record=True) as emitted:
                warnings.simplefilter("always")
                with self.assertRaises(TypeError) as caught:
                    self.operation(None, 1, flags=flags)
            self.assertEqual(str(caught.exception), "must be real number, not NoneType")
            self.assertEqual(caught.exception.__notes__, [f"while processing '{self.day_name}'"])
            self.assertEqual(emitted, [])

    def test_original_real_callback_error_keeps_identity_and_notes(self):
        failure = RuntimeError("original day refusal")
        failure.add_note("original day note")

        class Refuse:
            def __float__(self):
                raise failure

        backend.ephe.close()
        with self.assertRaises(RuntimeError) as caught:
            self.operation(Refuse(), 1)
        self.assertIs(caught.exception, failure)
        notes = ["original day note"]
        if self.lib:
            notes.append(f"while processing '{self.day_name}'")
        self.assertEqual(failure.__notes__, notes)
        self.assertIsNone(failure.__cause__)
        self.assertIsNone(failure.__context__)

    def test_leb_wide_masks_and_swiss_integer_domain(self):
        for operand in ("method", "flags"):
            for wide in (1 << 31, -(1 << 31) - 1, 2**65, 2**40 + 1):
                with self.subTest(operand=operand, value=wide):
                    with self.assertRaises(OverflowError) as caught:
                        self.operation(2451545, 1, **{operand: wide})
                    if self.lib:
                        self.assertEqual(caught.exception.__notes__, [f"while processing '{operand}'"])
        if not self.lib:
            with self.assertRaises(OverflowError) as caught:
                self.operation(2451545, 1, method=2**40 + 1)
            self.assertEqual(str(caught.exception), "signed integer is greater than maximum")
            self.assertEqual(vars(caught.exception), {})


class PublicNodApsTtInvocationTests(NodeInvocationChecks, unittest.TestCase):
    operation_name = "nod_aps"
    day_name = "tjdet"


if __name__ == "__main__":
    unittest.main()
