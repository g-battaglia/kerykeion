"""Counterfactuals for upstream HTTP identity and shipped original grants.

Only temporary manifest, notice and packaging copies are inspected; no network,
TLS engine, installation or Cargo command executes.
"""
import tempfile
import unittest
from pathlib import Path

import packaged_assets as policy

ROOT = Path(__file__).resolve().parents[2]


class TransportRootAssetTests(unittest.TestCase):
    """Reject changed upstream identities, grants and packaging declarations."""

    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        for relative in (
            "Cargo.toml", "Cargo.lock", "pyproject.toml", "assets/NOTICE",
            "assets/LOCAL-NOTICE.txt", "validation/dependencies/packaged-license-files.json",
            policy.TRANSPORT_ROOT_LICENSE,
        ):
            destination = self.root / relative
            destination.parent.mkdir(parents=True, exist_ok=True)
            destination.write_bytes((ROOT / relative).read_bytes())

    def test_locked_upstream_client_and_original_notices_are_admitted(self):
        self.assertEqual(policy.transport_root_asset_failures(self.root), [])

    def test_changed_client_source_archive_or_root_chain_is_rejected(self):
        path = self.root / "Cargo.lock"
        original = path.read_text()
        changes = (
            (policy.UREQ_ARCHIVE_SHA256, "0" * 64),
            (policy.ROOT_COMPAT_ARCHIVE_SHA256, "0" * 64),
            (policy.TRANSPORT_ROOT_ARCHIVE_SHA256, "0" * 64),
            ('"webpki-roots 0.26.11"', '"webpki-roots 0.26.12"'),
            ('source = "registry+https://github.com/rust-lang/crates.io-index"',
             'source = "git+https://example.invalid/changed"'),
        )
        for needle, replacement in changes:
            with self.subTest(input=needle):
                self.assertIn(needle, original)
                path.write_text(original.replace(needle, replacement))
                self.assertTrue(any("source or archive differs" in error
                                    for error in policy.transport_root_asset_failures(self.root)))
        path.write_text(original)

    def test_local_engine_patch_path_or_changed_tls_feature_is_rejected(self):
        path = self.root / "Cargo.toml"
        original = path.read_text()
        for changed in (
            original + '\n[patch.crates-io]\nureq = { path = "vendor/ureq" }\n',
            original.replace('version = "2.12",', 'path = "vendor/ureq",'),
            original.replace('features = ["tls"]', 'features = []'),
        ):
            with self.subTest(patch="patch.crates-io" in changed):
                path.write_text(changed)
                self.assertTrue(policy.transport_root_asset_failures(self.root))
        path.write_text(original)

    def test_original_license_notice_and_inventory_cannot_be_rebaselined(self):
        changes = (
            (policy.TRANSPORT_ROOT_LICENSE, b"Version 2.0", b"Version 0.0",
             "transport-root original license bytes differ"),
            ("assets/NOTICE", b"Kerykeion", b"Modified!",
             "original Source NOTICE must remain byte-identical"),
            ("validation/dependencies/packaged-license-files.json",
             (policy.TRANSPORT_ROOT_LICENSE + '",\n          "sha256": "'
              + policy.TRANSPORT_ROOT_LICENSE_SHA256).encode(),
             (policy.TRANSPORT_ROOT_LICENSE + '",\n          "sha256": "' + "0" * 64).encode(),
             "transport-root original license inventory differs"),
            ("assets/LOCAL-NOTICE.txt", b"CDLA-Permissive-2.0", b"missing-grant",
             "transport-root local attribution is incomplete"),
        )
        for relative, needle, replacement, expected in changes:
            with self.subTest(input=relative):
                path = self.root / relative
                original = path.read_bytes()
                self.assertIn(needle, original)
                path.write_bytes(original.replace(needle, replacement, 1))
                self.assertIn(expected, policy.transport_root_asset_failures(self.root))
                path.write_bytes(original)

    def test_notice_and_grant_packaging_are_required(self):
        path = self.root / "pyproject.toml"
        original = path.read_text()
        for pattern in ("assets/LOCAL-NOTICE.txt", "assets/licenses/rust/**/*"):
            with self.subTest(pattern=pattern):
                path.write_text(original.replace('"' + pattern + '"', '"missing"'))
                self.assertIn("transport-root notice/license packaging is missing: " + pattern,
                              policy.transport_root_asset_failures(self.root))
        path.write_text(original)


if __name__ == "__main__":
    unittest.main()
