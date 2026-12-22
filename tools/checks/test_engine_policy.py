"""Regression tests for manifest, graph and archive checks."""
import json
import sys
import tempfile
import unittest
from pathlib import Path
from zipfile import ZipFile

sys.path.insert(0, str(Path(__file__).resolve().parent))
import engine_policy as policy


class EnginePolicy(unittest.TestCase):
    def test_all_dependency_kinds_and_legacy_feature(self):
        for section in ["dependencies", "dev-dependencies", "build-dependencies",
                        "target.unix.dependencies", "workspace.dependencies"]:
            with self.subTest(section=section), self.assertRaisesRegex(ValueError, "forbidden"):
                policy.check_manifest(
                    f'[{section}]\nalias = {{ package = "rust-swisseph-bindings", optional = true }}'.encode(),
                    "Cargo.toml",
                )
        with self.assertRaisesRegex(ValueError, "native-swiss"):
            policy.check_manifest(b"[features]\nnative-swiss = []", "Cargo.toml")

    def test_transitive_package_and_renamed_edge(self):
        for name, edges in [("swisseph-rs", []), ("neutral", [{"name": "libswe", "rename": "neutral"}])]:
            with self.assertRaisesRegex(ValueError, "forbidden"):
                policy.check_graph({"packages": [{"name": name, "dependencies": edges, "manifest_path": "dep"}]})

    def test_notices_do_not_hide_code_or_data(self):
        policy.check_path("licenses/rust/rust-swisseph-bindings-2.0.1/LICENSE")
        policy.check_path("licenses/SwissEphemeris-LICENSE.txt")
        policy.check_path("tests/python_compatibility/test_oracle_swiss_ayanamsa_name.py")
        for path in [
            "src/backend/swiss/mod.rs", "src/native_swiss.rs", "private/sepl_18.se1", "libswe.so",
            "licenses/SEPL_18.SE1", "licenses/libSWE.so.2", "licenses/sefstars.txt", "src/swephlib.c",
            r"private\Swiss\mod.rs", "vendor/swisseph.py",
        ]:
            with self.subTest(path=path), self.assertRaises(ValueError):
                policy.check_path(path)

    def test_package_identity_and_all_python_dependency_sources(self):
        with self.assertRaisesRegex(ValueError, "forbidden"):
            policy.check_manifest(b'[package]\nname="libswe"', "Cargo.toml")
        for section, key in [
            ("build-system", "requires"), ("project", "dependencies"),
            ("project.optional-dependencies", "cli"), ("dependency-groups", "dev"),
            ("tool.maturin", "features"),
        ]:
            with self.subTest(section=section), self.assertRaisesRegex(ValueError, "forbidden"):
                policy.check_pyproject(f'[{section}]\n{key}=["pyswisseph>=2"]'.encode(), "pyproject.toml")
        policy.check_pyproject(b'[dependency-groups]\ndev=[{include-group="test"}]', "pyproject.toml")

    def test_wheel_requires_real_inventory_and_rejects_nested_components(self):
        with tempfile.TemporaryDirectory() as root:
            path = Path(root) / "candidate.whl"
            for dep in [None, "libephemeris-core", "rust-swisseph-bindings"]:
                with ZipFile(path, "w") as wheel:
                    wheel.writestr("product.dist-info/METADATA", "Name: product\n\nSwiss is unavailable.")
                    if dep:
                        wheel.writestr("product.dist-info/sboms/core.cyclonedx.json", json.dumps({
                            "bomFormat": "CycloneDX", "components": [
                                {"name": "core", "components": [{"name": dep}]},
                            ],
                        }))
                if dep == "libephemeris-core":
                    policy.check_wheel(path)
                else:
                    with self.assertRaises(ValueError):
                        policy.check_wheel(path)
