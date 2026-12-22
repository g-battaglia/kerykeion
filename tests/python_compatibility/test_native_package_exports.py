"""Public package errors, native version and exception construction."""

import unittest
from unittest.mock import patch

import kerykeion
from kerykeion import _native


class PackageExports(unittest.TestCase):
    def test_public_hook_enters_native(self):
        marker = object()
        with patch.object(_native, "package_export_getattr", create=True, return_value=marker):
            self.assertIs(kerykeion.__getattr__("not_exported"), marker)

    def test_public_exception_initialization_preserves_message(self):
        from kerykeion.schemas.exceptions import KerykeionException

        class PublicError(KerykeionException):
            pass

        for cls in (KerykeionException, PublicError):
            for message in ("diagnostic", "", None, 12, ["diagnostic"]):
                with self.subTest(cls=cls.__name__, message=message):
                    error = cls("initial")
                    self.assertIsNone(error.__init__(message))
                    self.assertEqual(len(error.args), 1)
                    self.assertIs(error.args[0], message)
                    self.assertEqual(str(error), str(message))
                    self.assertIs(type(error), cls)

    def test_public_version_is_the_native_build_identity(self):
        self.assertEqual(kerykeion.__version__, "7.0.0b1")
        self.assertEqual(kerykeion.__version__, _native.KERYKEION_VERSION)
