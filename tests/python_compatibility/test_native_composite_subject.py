"""Public composite frames and the predictive native calendar boundary."""

import ast
import subprocess
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

from documentation_additions_support import reference_docstring
from kerykeion import _native
from kerykeion.composite_subject import factory
from compatibility_paths import SOURCE_REPOSITORY
from kerykeion.predictive import utils as predictive

class NativeSignal(Exception):
    """Observe the native boundary without performing a calculation."""


class CompositeTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.source = subprocess.check_output(
            [
                "git",
                "-C",
                SOURCE_REPOSITORY,
                "show",
                "f7608a1dee404afc16a440e4bf565eeeec46bcbd:kerykeion/composite_subject/factory.py",
            ],
            text=True,
        )


    def test_public_signatures_and_docstrings_match_source(self):
        source = ast.parse(self.source)
        current = ast.parse(Path(factory.__file__).read_text())

        def functions(body):
            return {node.name: node for node in body if isinstance(node, ast.FunctionDef)}

        def declarations(expected, actual, name):
            self.assertEqual(ast.dump(expected.args), ast.dump(actual.args), name)
            self.assertEqual(
                ast.dump(expected.returns) if expected.returns is not None else None,
                ast.dump(actual.returns) if actual.returns is not None else None,
                name,
            )
            self.assertEqual(
                ast.get_docstring(expected, clean=False),
                reference_docstring("python/kerykeion/composite_subject/factory.py",
                    "CompositeSubjectFactory." + name, ast.get_docstring(actual, clean=False)), name,
            )

        original, implemented = functions(source.body), functions(current.body)
        for name in ('composite_frame', 'place_on_composite_frame', 'composite_house_cusps'):
            declarations(original[name], implemented[name], name)
        original_class = next(node for node in source.body
                              if isinstance(node, ast.ClassDef) and node.name == 'CompositeSubjectFactory')
        current_class = next(node for node in current.body
                             if isinstance(node, ast.ClassDef) and node.name == 'CompositeSubjectFactory')
        self.assertEqual(ast.get_docstring(original_class, clean=False),
                         ast.get_docstring(current_class, clean=False))
        original, implemented = functions(original_class.body), functions(current_class.body)
        for name in ('__init__', '__str__', '__repr__', '__eq__', '__hash__',
                     '__copy__', '__setitem__', '__getitem__',
                     'get_midpoint_composite_subject_model', 'get_davison_composite_subject_model'):
            declarations(original[name], implemented[name], name)


    def test_default_predictive_components_is_native(self):
        from kerykeion.ephemeris_backend import backend

        provider = SimpleNamespace(
            GREG_CAL=1,
            revjul=lambda jd, cal: (2000, 1, 1, 2.0),
        )
        with patch.object(backend, "ephe", provider):
            with patch.object(
                _native,
                "predictive_components",
                create=True,
                side_effect=NativeSignal("components"),
            ):
                self.assertRaisesRegex(
                    NativeSignal, "components", predictive.jd_to_ymd_hms, 2451545.0
                )



if __name__ == '__main__':
    unittest.main()
