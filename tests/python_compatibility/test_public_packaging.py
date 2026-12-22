"""Installed public packaging-resource checks, not full Python 1:1 acceptance.

Proves the PEP 561 marker (``kerykeion/py.typed``) and the AI-agent guide
(``kerykeion/llms.txt``) ship byte-identical to the pin inside the installed
wheel: file presence (absent before this slice), exact bytes via SHA-256,
guide header identity and no code-surface change. No engine import.
"""

import hashlib
import sys
from pathlib import Path
import unittest

import kerykeion  # noqa: E402

PACKAGE_DIR = Path(kerykeion.__file__).parent
PIN_LLMS_SHA256 = "a4437289c5fc5c77242f547675de697e40aa592635df43df04ae086b4eb80f25"
PIN_PY_TYPED_SHA256 = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"


class PublicPackagingTests(unittest.TestCase):
    """Packaging resources as installed wheel data."""

    def test_files_present_in_installed_package(self):
        self.assertTrue((PACKAGE_DIR / "py.typed").is_file(), "py.typed missing from installed package")
        self.assertTrue((PACKAGE_DIR / "llms.txt").is_file(), "llms.txt missing from installed package")

    def test_py_typed_is_empty_marker(self):
        data = (PACKAGE_DIR / "py.typed").read_bytes()
        self.assertEqual(data, b"", "py.typed must stay the empty PEP 561 marker")
        self.assertEqual(hashlib.sha256(data).hexdigest(), PIN_PY_TYPED_SHA256)

    def test_llms_sha_matches_pin(self):
        data = (PACKAGE_DIR / "llms.txt").read_bytes()
        self.assertEqual(hashlib.sha256(data).hexdigest(), PIN_LLMS_SHA256)

    def test_llms_header_identity(self):
        text = (PACKAGE_DIR / "llms.txt").read_text(encoding="utf-8")
        self.assertIn("Kerykeion AI Agent Guide", text)
        self.assertIn("6.0.3", text)

    def test_llms_not_importable_as_module(self):
        with self.assertRaises(ModuleNotFoundError):
            __import__("kerykeion.llms")

    def test_top_level_surface_unchanged(self):
        self.assertIn("AstrologicalSubjectFactory", kerykeion.__all__)
        self.assertIn("FixedStarDiscoveryFactory", kerykeion.__all__)
        self.assertNotIn("llms", sys.modules)


if __name__ == "__main__":
    unittest.main()
