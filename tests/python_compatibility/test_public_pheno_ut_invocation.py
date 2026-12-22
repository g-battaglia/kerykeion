"""Selected UT phenomena binding and full native result/error identity."""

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



class PublicPhenoUtInvocationTests(unittest.TestCase):
    def tearDown(self):
        if real_backend() == "swisseph":
            backend.ephe.select_analytical()
        else:
            backend.ephe.select_leb(str(DATA))

    def test_leb_degenerate_body_precedes_day_and_flags(self):
        backend.ephe.select_leb(str(DATA))
        for body in (14, -1):
            with self.subTest(body=body), self.assertRaisesRegex(
                TypeError, "^must be real number, not NoneType$"
            ) as caught:
                backend.ephe.pheno_ut(None, body, None)
            self.assertEqual(caught.exception.__notes__, ["while processing 'tjdut'"])
        assert_native_phenomena(
            self, backend.ephe, backend.Error, "pheno_ut", ("libephemeris",),
            [(2451545., 14, 2), (2451545., -1, 2)],
        )

    def test_selected_missing_default_and_operand_errors(self):
        for engine in self.engines():
            self.select_engine(engine)
            assert_phenomena_argument_errors(
                self, backend.ephe, engine, "pheno_ut", "tjdut",
            )
            self.assertEqual(
                backend.ephe.pheno_ut(2451545, 0),
                backend.ephe.pheno_ut(tjdut=2451545, planet=0, flags=2),
            )

    def test_original_full_native_tuple_and_refusal(self):
        requests = [(2451545., 1, 2), (2451545., 3, 18), (2451545., 9999, 2),
                    (2451545., 1, 32770), (2451545., 1, 2), (2451545., 999999, 2)]
        assert_native_phenomena(
            self, backend.ephe, backend.Error, "pheno_ut", self.engines(), requests,
        )

    def test_original_real_callback_error_keeps_identity_and_notes(self):
        failure = RuntimeError("original day refusal")

        class Refuse:
            def __float__(self):
                raise failure

        for engine in self.engines():
            self.select_engine(engine)
            failure.__notes__ = ["original day note"]
            with self.assertRaises(RuntimeError) as caught:
                backend.ephe.pheno_ut(Refuse(), 0)
            self.assertIs(caught.exception, failure)
            notes = ["original day note"]
            if engine == "libephemeris":
                notes.append("while processing 'tjdut'")
            self.assertEqual(failure.__notes__, notes)

    @staticmethod
    def engines():
        return ("libephemeris", "swisseph") if real_backend() == "swisseph" else ("libephemeris",)

    @staticmethod
    def select_engine(engine):
        if engine == "libephemeris":
            backend.ephe.select_leb(str(DATA))
        else:
            backend.ephe.select_analytical()


if __name__ == "__main__":
    unittest.main()
