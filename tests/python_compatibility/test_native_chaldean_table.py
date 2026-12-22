"""Public Chaldean table declarations and shared imported table identity."""
import ast
from pathlib import Path
import unittest


class NativeChaldeanTableTests(unittest.TestCase):
    def test_public_table_is_literal_declared_data(self):
        from kerykeion.dignities import data
        tree = ast.parse(Path(data.__file__).read_text())
        table = next(node for node in tree.body if isinstance(node, ast.AnnAssign)
                     and isinstance(node.target, ast.Name) and node.target.id == "CHALDEAN_DECANS")
        self.assertIsInstance(table.value, ast.Dict)
        self.assertEqual(ast.literal_eval(table.value), data.CHALDEAN_DECANS)
        self.assertEqual(list(data.CHALDEAN_DECANS), list(data.SIGN_CODES))
        self.assertTrue(all(len(row) == 3 for row in data.CHALDEAN_DECANS.values()))

    def test_public_table_and_factory_share_alias(self):
        from kerykeion.dignities import data, factory
        self.assertIs(factory.CHALDEAN_DECANS, data.CHALDEAN_DECANS)
        self.assertEqual(data.CHALDEAN_DECANS["Ari"], ["Mars", "Sun", "Venus"])
        self.assertEqual(data.CHALDEAN_DECANS["Pis"], ["Saturn", "Jupiter", "Mars"])


if __name__ == "__main__":
    unittest.main()
