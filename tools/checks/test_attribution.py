"""Counterfactuals for exact native attribution sites and their original grants."""
import tempfile
import unittest
from pathlib import Path

import attribution as policy

ROOT = Path(__file__).resolve().parents[2]
CURRENT_SITES = (
    "src/backend/data_setup/vendor_dotenv.rs",
    "src/platform/ffi/local_time.rs",
    "src/rendering/svg_minify.rs",
    "tests/api/renderer_detail_contracts.rs",
)


class SourceAttributionTests(unittest.TestCase):
    """Keep current source attribution narrow and original legal bytes immutable."""

    def test_current_attribution_is_admitted_only_at_its_actual_owner(self):
        for relative in CURRENT_SITES:
            source = (ROOT / relative).read_text()
            with self.subTest(owner=relative):
                self.assertEqual(policy.unreviewed_license_mentions(relative, source), [])
                self.assertTrue(policy.unreviewed_license_mentions("src/unreviewed.rs", source))

    def test_attributed_owner_does_not_exempt_another_license_claim(self):
        for relative in CURRENT_SITES:
            source = (ROOT / relative).read_text()
            with self.subTest(owner=relative):
                changed = source + "\n// Additional MIT grant for this implementation.\n"
                self.assertEqual(policy.unreviewed_license_mentions(relative, changed),
                                 [len(changed.splitlines())])

    def test_actual_original_grant_bytes_remain_required(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            for files in policy.REVIEWED_SOURCE_GRANTS.values():
                for relative in files:
                    destination = root / relative
                    destination.parent.mkdir(parents=True, exist_ok=True)
                    destination.write_bytes((ROOT / relative).read_bytes())
            self.assertEqual(policy.source_grant_failures(root), [])
            for relative in (
                "LICENSE", "assets/licenses/CPython-3.12.13-LICENSE.txt",
                "assets/licenses/CPython-3.14.7-LICENSE.txt",
            ):
                with self.subTest(grant=relative):
                    path = root / relative
                    original = path.read_bytes()
                    path.write_bytes(original + b"\nchanged original grant\n")
                    self.assertTrue(any(error.endswith(":" + relative)
                                        for error in policy.source_grant_failures(root)))
                    path.write_bytes(original)


if __name__ == "__main__":
    unittest.main()
