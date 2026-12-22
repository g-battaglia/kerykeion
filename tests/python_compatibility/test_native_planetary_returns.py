"""Public return declarations and explicit typed Native routes."""
import ast
import os
from pathlib import Path
import unittest
from unittest.mock import patch

from kerykeion import _native
from documentation_additions_support import expected_product_wording
from installed_charts_support import subject
from kerykeion.planetary_returns import factory
import kerykeion.astrological_subject.factory as subjects

ROOT=Path(__file__).resolve().parents[2]
SOURCE_ROOT = Path(os.environ.get("KERYKEION_SOURCE_ROOT", ROOT / "target/oracle/6.0.3/source"))


class NativePlanetaryReturns(unittest.TestCase):
    def test_typed_routes_are_registered(self):
        for name in ('planetary_return_initialize','planetary_return_iso',
                     'planetary_return_date','planetary_return_julian_day'):
            self.assertTrue(callable(getattr(_native,name)))

    def test_public_signatures_and_docstrings_match_pinned_declarations(self):
        def declaration(text):
            tree=ast.parse(text)
            return next(node for node in tree.body if isinstance(node,ast.ClassDef) and node.name=='PlanetaryReturnFactory')
        original = (SOURCE_ROOT / "kerykeion/planetary_returns/factory.py").read_text()
        source = declaration(expected_product_wording("planetary_returns/factory.py", original))
        candidate = declaration((ROOT / "python/kerykeion/planetary_returns/factory.py").read_text())
        def public_methods(node):
            return {method.name:method for method in node.body if isinstance(method,ast.FunctionDef) and
                    (not method.name.startswith('_') or method.name=='__init__')}
        original,current=public_methods(source),public_methods(candidate)
        self.assertEqual(set(original),set(current))
        self.assertEqual(ast.get_docstring(source,clean=False),ast.get_docstring(candidate,clean=False))
        for name,method in original.items():
            with self.subTest(method=name):
                self.assertEqual(ast.dump(method.args),ast.dump(current[name].args))
                self.assertEqual(ast.dump(method.returns) if method.returns else None,
                                 ast.dump(current[name].returns) if current[name].returns else None)
                self.assertEqual(ast.get_docstring(method,clean=False),ast.get_docstring(current[name],clean=False))
                body=current[name].body[1:]
                self.assertEqual(len(body),1)
                if name == "__init__":
                    self.assertIsInstance(body[0], ast.Expr)
                    self.assertEqual(ast.unparse(body[0].value.func), "self.__dict__.update")
                    entry = body[0].value.args[0]
                    self.assertEqual(ast.unparse(entry.func), "_native.planetary_return_initialize")
                else:
                    self.assertIsInstance(body[0], ast.Return)
                    entry = body[0].value
                    self.assertTrue(ast.unparse(entry.func).startswith("_native.planetary_return_"))
                self.assertFalse(entry.args)
                self.assertTrue(entry.keywords)

    def test_iso_delegate_preserves_explicit_arguments(self):
        natal = subject()
        instance = factory.PlanetaryReturnFactory(
            natal, online=False, lat=natal.lat, lng=natal.lng, tz_str=natal.tz_str,
        )
        token=object()
        with patch.object(_native,'planetary_return_iso',return_value=token) as native:
            self.assertIs(instance.next_return_from_iso_formatted_time('2002-01-01','Lunar',True),token)
            native.assert_called_once_with(
                configuration=instance._return_inputs(), iso="2002-01-01", arg="Lunar",
                backwards=True, mode=0, table=None, result_type=factory.PlanetReturnModel,
            )
            self.assertIs(native.call_args.kwargs["configuration"]["subject"], instance.subject)

    def test_public_heliocentric_table_rebinding_is_read_at_entry(self):
        natal = subject()
        instance = factory.PlanetaryReturnFactory(
            natal, online=False, lat=natal.lat, lng=natal.lng, tz_str=natal.tz_str,
        )
        table={'Mars':2};token=object()
        with patch.object(subjects,'STANDARD_PLANETS',table),patch.object(_native,'planetary_return_julian_day',return_value=token) as native:
            self.assertIs(instance.next_heliocentric_return('Mars',2451545.0),token)
            native.assert_called_once_with(
                configuration=instance._return_inputs(), jd=2451545.0, arg="Mars",
                backwards=False, mode=1, table=table, result_type=factory.PlanetReturnModel,
            )
            self.assertIs(native.call_args.kwargs["table"], table)

if __name__=='__main__':unittest.main()
