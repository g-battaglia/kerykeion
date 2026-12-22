"""Selected TT phenomena binding and full native result/error identity."""

import importlib.abc
import sys
import unittest

from compatibility_paths import LEB_FILE as DATA, real_backend
from phenomena_sdk_support import assert_native_phenomena, assert_phenomena_argument_errors


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(fullname)


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion.ephemeris_backend import backend  # noqa: E402





class PublicPhenoTtInvocationTests(unittest.TestCase):
    def tearDown(self):
        if real_backend() == "swisseph":
            backend.ephe.select_analytical()
        else:
            backend.ephe.select_leb(str(DATA))

    def test_leb_degenerate_body_precedes_day_and_flags(self):
        backend.ephe.select_leb(str(DATA))
        for body in (14, -1):
            with self.subTest(body=body):
                with self.assertRaisesRegex(TypeError, "^must be real number, not NoneType$") as caught:
                    backend.ephe.pheno(None, body, None)
                self.assertEqual(caught.exception.__notes__, ["while processing 'tjdet'"])
                result = backend.ephe.pheno(2451545., body, 2)
                self.assertIs(type(result), tuple)
                self.assertEqual(len(result), 20)
                expected = (0., 0., 0., 180.) + (0.,) * 16
                if body == 14:
                    self.assertEqual(result, expected)
                else:
                    self.assertTrue(all(word != word for word in result[:3]))
                    self.assertEqual(result[3:], (0.,) * 17)

    def test_selected_missing_default_and_operand_errors(self):
        for engine in self.engines():
            if engine == "leb":
                backend.ephe.select_leb(str(DATA))
            else:
                backend.ephe.select_analytical()
            assert_phenomena_argument_errors(
                self, backend.ephe, ("libephemeris" if engine == "leb" else "swisseph"), "pheno", "tjdet",
            )
            self.assertEqual(
                backend.ephe.pheno(2451545, 0),
                backend.ephe.pheno(tjdet=2451545, planet=0, flags=2),
            )

    def test_original_full_native_tuple_and_refusal(self):
        engines = ("libephemeris", "swisseph") if real_backend() == "swisseph" else ("libephemeris",)
        requests = [(2451545., 1, 2), (2451545., 3, 18), (2451545., 9999, 2),
                    (2451545., 1, 32770), (2451545., 1, 2), (2451545., 999999, 2)]
        assert_native_phenomena(self, backend.ephe, backend.Error, "pheno", engines, requests)

    def test_original_real_callback_error_keeps_identity_and_notes(self):
        failure = RuntimeError("original day refusal")
        failure.add_note("original day note")

        class Refuse:
            def __float__(self):
                raise failure

        for engine in self.engines():
            if engine == "leb":
                backend.ephe.select_leb(str(DATA))
            else:
                backend.ephe.select_analytical()
            with self.assertRaises(RuntimeError) as caught:
                backend.ephe.pheno(Refuse(), 0)
            self.assertIs(caught.exception, failure)
            notes = ["original day note"]
            if engine == "leb":
                notes.append("while processing 'tjdet'")
            self.assertEqual(failure.__notes__, notes)
            failure.__notes__ = ["original day note"]

    def test_tt_day_failure_precedes_invalid_body(self):
        backend.ephe.select_leb(str(DATA))
        with self.assertRaisesRegex(TypeError, "^must be real number, not NoneType$") as caught:
            backend.ephe.pheno(None, None)
        self.assertEqual(caught.exception.__notes__, ["while processing 'tjdet'"])

    def test_selected_wide_flag_domain(self):
        for engine in self.engines():
            if engine == "leb":
                backend.ephe.select_leb(str(DATA))
            else:
                backend.ephe.select_analytical()
            with self.assertRaisesRegex(
                OverflowError, "^Python int too large to convert to C long$"
            ) as caught:
                backend.ephe.pheno(2451545, 0, flags=2**65)
            expected = ["while processing 'flags'"] if engine == "leb" else []
            self.assertEqual(getattr(caught.exception, "__notes__", []), expected)

    @staticmethod
    def engines():
        return ("leb", "analytical") if real_backend() == "swisseph" else ("leb",)


if __name__ == "__main__":
    unittest.main()
