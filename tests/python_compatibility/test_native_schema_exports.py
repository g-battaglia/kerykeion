"""Public schema export routes, names and Kerykeion-level missing-name errors."""

import importlib
import unittest
from unittest.mock import patch


class SchemaExports(unittest.TestCase):
    def test_both_hooks_require_native_entry(self):
        from kerykeion import _native

        module = importlib.import_module('kerykeion.schemas')
        marker = object()
        with patch.object(_native, 'schema_export', return_value=marker) as native:
            self.assertIs(module.__getattr__('not_exported'), marker)
            native.assert_called_once_with(name='not_exported')
        with patch.object(_native, 'schema_exports', return_value=marker) as native:
            self.assertIs(module.__dir__(), marker)
            native.assert_called_once_with()

    def test_public_model_exports_and_unknown_name(self):
        module = importlib.import_module('kerykeion.schemas')
        for name in ['LunationModel', 'OccultationModel', 'ACGLinePointModel']:
            self.assertIn(name, module.__dir__())
            self.assertIs(module.__getattr__(name), getattr(module, name))
        with self.assertRaises(AttributeError) as caught:
            module.__getattr__('not_exported')
        self.assertEqual(str(caught.exception),
                         "module 'kerykeion.schemas' has no attribute 'not_exported'")
