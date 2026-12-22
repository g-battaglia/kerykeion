"""Canonical public dominant data declarations and strategy protocol."""
import ast
from pathlib import Path
import subprocess
import unittest
from kerykeion.dominants import data
from compatibility_paths import SOURCE_REPOSITORY

ROOT = Path(__file__).resolve().parents[2]
PIN = "f7608a1dee404afc16a440e4bf565eeeec46bcbd"


def source_text(name):
    return subprocess.check_output(
        ["git", "-C", str(SOURCE_REPOSITORY), "show", f"{PIN}:kerykeion/dominants/{name}"],
        text=True,
    )


class NativeDominantsDataEssentials(unittest.TestCase):
    def test_public_orb_table_matches_the_declared_aspects(self):
        self.assertEqual(list(data.ASPECT_ORB_BY_NAME.items()), [(str(row["name"]), float(row["orb"])) for row in data.DOMINANT_ASPECTS])
    def test_public_literal_tables_are_the_pinned_declarations(self):
        def literal_rows(text):
            rows = {}
            for node in ast.parse(text).body:
                if isinstance(node, ast.AnnAssign) and isinstance(node.target, ast.Name):
                    try: rows[node.target.id] = ast.literal_eval(node.value)
                    except (ValueError, TypeError): pass
            return rows
        expected = literal_rows(source_text("data.py"))
        for name, value in expected.items():
            with self.subTest(name=name):
                actual = getattr(data, name)
                self.assertIs(type(actual), type(value))
                self.assertEqual(actual, value)
                if isinstance(value, dict):
                    self.assertEqual(list(actual.items()), list(value.items()))
    def test_protocol_compute_remains_the_pinned_ellipsis_declaration(self):
        methods = []
        for text in (source_text("base.py"), (ROOT / "python/kerykeion/dominants/base.py").read_text()):
            cls = next(n for n in ast.parse(text).body if isinstance(n, ast.ClassDef) and n.name == "DominantStrategy")
            method = next(n for n in cls.body if isinstance(n, ast.FunctionDef) and n.name == "compute")
            methods.append(ast.dump(method))
        self.assertEqual(*methods)

if __name__ == "__main__": unittest.main()
