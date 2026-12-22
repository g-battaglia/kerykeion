"""Public angular method metadata and results on the selected backend."""

import unittest


class AngleTests(unittest.TestCase):
    """Public geometry metadata and results use the actual Rust-owned handle."""

    def test_public_declared_parameters_and_docstrings(self):
        import inspect
        from kerykeion.ephemeris_backend import backend
        parameters = {
            "degnorm": ("x",), "radnorm": ("x",),
            "rad_midp": ("x", "y"), "deg_midp": ("x1", "x2"),
            "difdegn": ("p1", "p2"), "difdeg2n": ("p1", "p2"),
            "difrad2n": ("p1", "p2"), "cotrans": ("coord", "eps"),
        }
        for name, expected in parameters.items():
            with self.subTest(operation=name):
                method = getattr(backend.ephe, name)
                self.assertEqual(tuple(inspect.signature(method).parameters), expected)
                self.assertTrue(inspect.getdoc(method))

    def test_ordinary_public_geometry_shapes(self):
        import math
        from kerykeion.ephemeris_backend import backend
        for name, arguments in (
            ("degnorm", (-10.0,)), ("radnorm", (-1.0,)),
            ("rad_midp", (0.0, 1.0)), ("deg_midp", (359.0, 1.0)),
            ("difdegn", (10.0, 20.0)), ("difdeg2n", (10.0, 20.0)),
            ("difrad2n", (1.0, 2.0)),
        ):
            with self.subTest(operation=name):
                value = getattr(backend.ephe, name)(*arguments)
                self.assertIs(type(value), float)
                self.assertTrue(math.isfinite(value))
        for name, arguments, length in (
            ("cotrans", ((123.5, -42.25, 1.25), 23.4392911), 3),
            ("cotrans_sp", ((123.5, -42.25, 1.25, -0.75, 0.125, 0.01), 23.4392911), 6),
        ):
            with self.subTest(operation=name):
                value = getattr(backend.ephe, name)(*arguments)
                self.assertIs(type(value), tuple)
                self.assertEqual(len(value), length)
                self.assertTrue(all(type(word) is float for word in value))

    def test_invalid_declared_geometry_inputs_refuse_clearly(self):
        from failures import expect_public_failure
        from kerykeion.ephemeris_backend import backend

        coordinate_error = TypeError if backend.BACKEND_NAME == "swisseph" else IndexError
        for name, arguments, error in (
            ("degnorm", ("bad",), TypeError),
            ("rad_midp", (None, 1.0), TypeError),
            ("cotrans", ((1.0, 2.0), 23.0), coordinate_error),
            ("cotrans_sp", ((1.0, 2.0, 3.0), 23.0), coordinate_error),
        ):
            with self.subTest(operation=name), expect_public_failure(self, error):
                getattr(backend.ephe, name)(*arguments)


if __name__ == "__main__":
    unittest.main()
