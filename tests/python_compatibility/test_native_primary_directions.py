"""Typed primary-direction public delegates preserve declarations and isolation."""
import ast
import inspect
import subprocess
from pathlib import Path
import unittest
from unittest.mock import patch
from kerykeion import _native
from compatibility_paths import SOURCE_REPOSITORY
from kerykeion.primary_directions import factory


class NativePrimaryDirectionsTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.source = ast.parse(subprocess.check_output([
            'git', '-C', SOURCE_REPOSITORY, 'show',
            'f7608a1dee404afc16a440e4bf565eeeec46bcbd:kerykeion/primary_directions/factory.py'], text=True))

    def test_public_signatures_and_docstrings(self):
        source = next(node for node in self.source.body if isinstance(node, ast.ClassDef) and node.name == 'PrimaryDirectionsFactory')
        current = ast.parse(Path(factory.__file__).read_text())
        current = next(node for node in current.body if isinstance(node, ast.ClassDef) and node.name == 'PrimaryDirectionsFactory')
        for name in ('compute', 'compute_speculum'):
            before = next(node for node in source.body if isinstance(node, ast.FunctionDef) and node.name == name)
            after = next(node for node in current.body if isinstance(node, ast.FunctionDef) and node.name == name)
            self.assertEqual(ast.dump(before.args), ast.dump(after.args))
            self.assertEqual(ast.dump(before.returns), ast.dump(after.returns))
            self.assertEqual(ast.get_docstring(before), ast.get_docstring(after))
            self.assertEqual(len(after.body), 2)
        self.assertEqual(list(inspect.signature(factory.PrimaryDirectionsFactory.compute).parameters), ['subject', 'max_years', 'rate_key', 'aspects'])

    def test_explicit_public_table_arguments(self):
        subject = object()
        points, angles = ['Moon', 'Sun'], {'owned': 40.5}
        with patch.object(factory.PrimaryDirectionsFactory, 'DIRECTION_POINTS', points), patch.object(factory.PrimaryDirectionsFactory, 'ASPECT_ANGLES', angles), patch.object(_native, 'primary_direction_compute', return_value='owned') as entry:
            self.assertEqual(factory.PrimaryDirectionsFactory.compute(subject, max_years=20., rate_key='naibod', aspects=['owned']), 'owned')
            entry.assert_called_once_with(
                subject=subject, maximum=20.0, key='naibod', aspects=['owned'], points=points, angles=angles,
                planets=factory.astrological_subject_factory.STANDARD_PLANETS, result_type=factory.PrimaryDirectionModel,
            )
        with patch.object(_native, 'primary_direction_speculum', return_value=[]) as entry:
            self.assertEqual(factory.PrimaryDirectionsFactory.compute_speculum(subject), [])
            entry.assert_called_once_with(
                subject=subject, points=factory.PrimaryDirectionsFactory.DIRECTION_POINTS,
                angles=factory.PrimaryDirectionsFactory.ASPECT_ANGLES,
                planets=factory.astrological_subject_factory.STANDARD_PLANETS, result_type=factory.SpeculumEntryModel,
            )


if __name__ == '__main__': unittest.main()
