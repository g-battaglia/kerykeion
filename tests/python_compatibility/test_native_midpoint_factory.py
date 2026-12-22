"""Typed midpoint delegates preserve public declarations and boundary ownership."""
import ast
import subprocess
from pathlib import Path
import unittest
from unittest.mock import patch
from compatibility_paths import SOURCE_REPOSITORY
from kerykeion import _native
from kerykeion.midpoints import factory
from kerykeion.predictive import utils

ROOT = Path(__file__).resolve().parents[2]
PIN = "f7608a1dee404afc16a440e4bf565eeeec46bcbd"

class NativeSignal(Exception): pass

class NativeMidpointFactoryTests(unittest.TestCase):
    def test_public_declarations_are_unchanged(self):
        for relative,names in [("midpoints/factory.py",("compute","compute_active_midpoint_points")),("predictive/utils.py",("gather_active_points","build_aspect_settings"))]:
            source = subprocess.check_output(["git","-C",SOURCE_REPOSITORY,"show",PIN+":kerykeion/"+relative],text=True)
            candidate=(ROOT/"python/kerykeion"/relative).read_text()
            def declarations(text):
                return {node.name:(ast.dump(node.args),ast.dump(node.returns),ast.get_docstring(node)) for node in ast.walk(ast.parse(text)) if isinstance(node,ast.FunctionDef) and node.name in names}
            self.assertEqual(declarations(source),declarations(candidate))
        self.assertFalse(any(isinstance(n,ast.FunctionDef) and n.name.startswith('_') for n in ast.walk(ast.parse((ROOT/'python/kerykeion/midpoints/factory.py').read_text()))))

    def test_four_public_methods_enter_typed_native(self):
        for name,call in [("midpoint_compute",lambda:factory.MidpointFactory.compute(object())),("midpoint_active",lambda:factory.MidpointFactory.compute_active_midpoint_points(object(),[])),("predictive_gather",lambda:utils.gather_active_points(object(),None)),("predictive_aspect_settings",lambda:utils.build_aspect_settings(1.0,None))]:
            with self.subTest(name=name),patch.object(_native,name,side_effect=NativeSignal):
                with self.assertRaises(NativeSignal):call()

if __name__=='__main__': unittest.main()
