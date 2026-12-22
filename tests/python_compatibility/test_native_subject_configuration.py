"""Public subject declarations after removing private preparation protocols."""

import ast
import subprocess
import unittest
from pathlib import Path

from kerykeion.astrological_subject import factory
from compatibility_paths import SOURCE_REPOSITORY
from documentation_additions_support import expected_product_wording, reference_docstring


class PublicSubjectDeclarations(unittest.TestCase):
    def test_public_declarations_and_docstrings_match_reference(self):
        source = subprocess.check_output(
            ['git', '-C', SOURCE_REPOSITORY, 'show',
             'f7608a1dee404afc16a440e4bf565eeeec46bcbd:kerykeion/astrological_subject/factory.py'],
            text=True,
        )
        def declarations(text):
            result = {}
            def visit(nodes, prefix=''):
                for node in nodes:
                    if not isinstance(node, (ast.ClassDef, ast.FunctionDef)):
                        continue
                    if node.name.startswith('_') and not node.name.startswith('__'):
                        continue
                    key = prefix + node.name
                    values = [reference_docstring(
                        "python/kerykeion/astrological_subject/factory.py", key,
                        ast.get_docstring(node, clean=False))]
                    if isinstance(node, ast.FunctionDef):
                        values.extend([ast.dump(node.args), ast.dump(node.returns) if node.returns else None])
                    else:
                        values.append([ast.dump(field) for field in node.body if isinstance(field, ast.AnnAssign)])
                        visit(node.body, key + '.')
                    result[key] = values
            visit(ast.parse(text).body)
            return result
        expected = expected_product_wording("astrological_subject/factory.py", source)
        self.assertEqual(declarations(expected), declarations(Path(factory.__file__).read_text()))


if __name__ == '__main__':
    unittest.main()
