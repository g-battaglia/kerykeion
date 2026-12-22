"""Typed releasing delegates retain the public declaration and explicit tables."""
import ast
from pathlib import Path
import subprocess
import unittest
from unittest.mock import patch
from kerykeion import _native
from compatibility_paths import SOURCE_REPOSITORY
from kerykeion.zodiacal_releasing import factory


class NativeZodiacalReleasingTests(unittest.TestCase):
    def test_public_signature_docstring_and_single_delegate(self):
        source = ast.parse(subprocess.check_output(['git', '-C', SOURCE_REPOSITORY, 'show', 'f7608a1dee404afc16a440e4bf565eeeec46bcbd:kerykeion/zodiacal_releasing/factory.py'], text=True))
        current = ast.parse(Path(factory.__file__).read_text())
        methods = []
        for tree in (source, current):
            methods.append(next(node for node in ast.walk(tree) if isinstance(node, ast.FunctionDef) and node.name == 'from_subject'))
        self.assertEqual(ast.dump(methods[0].args), ast.dump(methods[1].args))
        self.assertEqual(ast.dump(methods[0].returns), ast.dump(methods[1].returns))
        self.assertEqual(ast.get_docstring(methods[0]), ast.get_docstring(methods[1]))
        self.assertEqual(len(methods[1].body), 2)
    def test_explicit_live_public_tables(self):
        subject, years, rulers = object(), {'Ari': 3}, {'Ari': 'Owned'}
        with patch.object(factory, 'GENERAL_YEARS', years), patch.object(factory, 'TRADITIONAL_RULERS', rulers), patch.object(factory, 'TROPICAL_YEAR_DAYS', 360.), patch.object(_native, 'zodiacal_releasing_from_subject', return_value='owned') as entry:
            self.assertEqual(factory.ZodiacalReleasingFactory.from_subject(subject, lot='spirit', levels=3, target_date='2026-01-01', life_cap_years=50), 'owned')
            entry.assert_called_once_with(subject=subject, lot='spirit', levels=3, target_date='2026-01-01',
                                          life_cap_years=50, signs=factory.SIGN_CODES, general_years=years,
                                          rulers=rulers, tropical_year_days=360.0)


if __name__ == '__main__': unittest.main()
