"""Typed heliacal public declarations, callback errors and chronological merge."""

import ast
import importlib
from pathlib import Path
import sys
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from test_differential_heliacal import HeliacalEphe, heliacal_provider
from documentation_additions_support import expected_product_wording
from compatibility_paths import SOURCE_ROOT
from kerykeion.heliacal.factory import HeliacalEventModel, HeliacalFactory
from kerykeion.schemas.exceptions import KerykeionException


class NativeHeliacalFactoryTests(unittest.TestCase):
    def test_public_declarations_and_typed_delegates(self):
        import kerykeion.heliacal.factory as factory

        original = (SOURCE_ROOT / "kerykeion/heliacal/factory.py").read_text()
        reference = ast.parse(expected_product_wording("heliacal/factory.py", original))
        candidate = ast.parse(Path(factory.__file__).read_text())
        for name in ("HeliacalEventModel", "HeliacalFactory"):
            expected = next(node for node in reference.body
                            if isinstance(node, ast.ClassDef) and node.name == name)
            actual = next(node for node in candidate.body
                          if isinstance(node, ast.ClassDef) and node.name == name)
            self.assertEqual(ast.get_docstring(actual, clean=False),
                             ast.get_docstring(expected, clean=False))
            if name == "HeliacalEventModel":
                self.assertEqual(ast.dump(actual), ast.dump(expected))
                continue
            for method in ("__init__", "next_heliacal_rising", "search_events"):
                old = next(node for node in expected.body
                           if isinstance(node, ast.FunctionDef) and node.name == method)
                new = next(node for node in actual.body
                           if isinstance(node, ast.FunctionDef) and node.name == method)
                self.assertEqual(ast.dump(new.args), ast.dump(old.args))
                self.assertEqual(ast.dump(new.returns), ast.dump(old.returns))
                documentation = ast.get_docstring(new, clean=False)
                if method == "__init__":
                    self.assertIn("ephemeris directory", documentation)
                    self.assertIn("None uses the configured public data path", documentation)
                    self.assertIn("construction changes no global engine state", documentation)
                else:
                    self.assertEqual(documentation, ast.get_docstring(old, clean=False))
                statements = new.body[1:] if ast.get_docstring(new) else new.body
                self.assertEqual(len(statements), 1)
                route, state_input = {
                    "__init__": ("heliacal_state", ("ephe_path", "ephe_path")),
                    "next_heliacal_rising": ("heliacal_next", ("state", "self._state")),
                    "search_events": ("heliacal_search", ("state", "self._state")),
                }[method]
                if method == "__init__":
                    self.assertIsInstance(statements[0], ast.Assign)
                    self.assertEqual([ast.unparse(target) for target in statements[0].targets],
                                     ["self._state"])
                else:
                    self.assertIsInstance(statements[0], ast.Return)
                call = statements[0].value
                self.assertIsInstance(call, ast.Call)
                self.assertIsInstance(call.func, ast.Attribute)
                self.assertEqual(call.func.value.id, "_native")
                self.assertEqual(call.func.attr, route)
                self.assertFalse(call.args)
                self.assertEqual((call.keywords[0].arg, ast.unparse(call.keywords[0].value)),
                                 state_input)

    def test_public_no_event_callback_preserves_cause(self):
        backend = importlib.import_module("kerykeion.ephemeris_backend.backend")
        marker = ValueError("empty synthetic visibility window")
        with heliacal_provider(HeliacalEphe()), patch.object(
                backend.ephe, "heliacal_ut", side_effect=marker):
            with self.assertRaises(KerykeionException) as caught:
                HeliacalFactory().next_heliacal_rising(
                    2451544.5, "Venus", (12.0, 41.0, 0.0))
        self.assertIs(caught.exception.__cause__, marker)
        self.assertIn("No heliacal rising found for 'Venus'", str(caught.exception))
        self.assertIn("JD 2451544.50000", str(caught.exception))

    def test_public_merge_returns_canonical_models_in_chronological_order(self):
        backend = importlib.import_module("kerykeion.ephemeris_backend.backend")
        start = 2451544.5
        rows = {
            ("Venus", 1): [start + 1, start + 6],
            ("Venus", 2): [start + 3, start + 7],
            ("Venus", 3): [start + 2, start + 8],
            ("Mars", 1): [start + 4, start + 9],
            ("Mars", 2): [start + 5, start + 10],
        }
        def event(jd, geopos, atmo, observer, body, kind, flags):
            values = rows.get((body, kind), [])
            if not values:
                raise ValueError("empty synthetic visibility window")
            return values.pop(0), 0.0, 0.0
        with heliacal_provider(HeliacalEphe()), patch.object(
                backend.ephe, "heliacal_ut", event):
            result = HeliacalFactory().search_events(start, (12.0, 41.0, 0.0),
                count=4, planets=["VENUS", "Mars", "venus"], event_types=[1, 2, 3])
        self.assertEqual([item.julian_day for item in result],
                         [start + 1, start + 2, start + 3, start + 4])
        self.assertEqual([(item.planet_name, item.event_type) for item in result], [
            ("Venus", "heliacal_rising"), ("Venus", "evening_first"),
            ("Venus", "heliacal_setting"), ("Mars", "heliacal_rising")])
        for item in result:
            self.assertIsInstance(item, HeliacalEventModel)
            self.assertEqual(item.model_fields_set,
                             {"event_type", "julian_day", "planet_name", "datestamp"})


if __name__ == "__main__":
    unittest.main()
