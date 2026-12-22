"""Synthetic negative controls for the finite S1 production-emulation gate."""

from pathlib import Path
import tempfile
import unittest

from tools.checks import architecture_boundaries as gate


class S1EmulationTests(unittest.TestCase):
    def test_retired_implementation_paths_are_rejected(self):
        for relative in (
            "crates/geonames-http", "vendor/ureq-2.12.1",
            "src/subjects/location/source_cache_policy.rs",
            "crates/python/src/cli_service.rs", "cli/kerykeion_cli",
            "src/foundation/codec_registry.rs", "src/foundation/unicode_escape/names.rs",
            "crates/cli/src/terminal_startup.rs", "src/platform/locale.rs",
        ):
            with self.subTest(path=relative), tempfile.TemporaryDirectory() as folder:
                root = Path(folder)
                path = root / relative
                path.parent.mkdir(parents=True, exist_ok=True)
                path.touch()
                self.assertTrue(any("retired emulation path" in item for item in gate.check(root)))

    def test_rust_environment_reads_and_dispatch_are_rejected(self):
        for text in (
            'fn read() { std::env::var_os("PYTHONIOENCODING"); }',
            'fn read() { services.var_os("PYTHONHASHSEED"); }',
            'fn read() { env.get(r#"PYTHONWARNINGS"#); }',
            'fn write() { std::env::set_var("PYTHONHASHSEED", "0"); }',
            'fn read(key: &str) { match key { "PYTHONUTF8" => 1, _ => 0 }; }',
            'fn read() { py.import("requests_cache"); }',
            'fn read() { py.import("svg_polish"); }',
            'fn read() { py.import("erfa.ufunc"); }',
            'fn read() { let source = c"def value():\\n    from erfa.ufunc import gd2gc\\n"; }',
        ):
            with self.subTest(text=text):
                self.assertTrue(gate.inspect_rust(text))

    def test_python_environment_aliases_and_http_imports_are_rejected(self):
        for text in (
            'import os\nvalue = os.environ.get("PYTHONHASHSEED")',
            'import os as host\nvalue = host.getenv("PYTHONIOENCODING")',
            'from os import environ as settings\nvalue = settings["PYTHONUTF8"]',
            'from os import getenv as read\nvalue = read("PYTHONWARNINGS")',
            'import os\nvalue = os.getenv(key="PYTHONUTF8")',
            'import os\nos.putenv("PYTHONHASHSEED", "0")',
            'import requests_cache', 'from urllib3 import PoolManager',
            'from svg_polish import optimize', 'from erfa.ufunc import gd2gc',
            'import importlib\nimportlib.import_module("requests_cache")',
        ):
            with self.subTest(text=text):
                self.assertTrue(gate.inspect_python(text))

    def test_retired_private_dispatch_is_rejected_in_both_languages(self):
        for name in gate.RETIRED_BINDINGS:
            with self.subTest(name=name):
                self.assertIn("retired private compatibility binding: " + name,
                              gate.inspect_rust(f'fn {name}() {{}}'))
                self.assertIn("retired private compatibility binding: " + name,
                              gate.inspect_rust(f'let token = c"{name}";'))
                for text in (f'def {name}(): pass', f'_native.{name}()',
                             f'getattr(_native, "{name}")', f'from old import {name}'):
                    with self.subTest(text=text):
                        self.assertIn("retired private compatibility binding: " + name,
                                      gate.inspect_python(text))

    def test_declaration_protocols_and_prose_are_not_private_dispatch(self):
        names = " ".join(sorted(gate.RETIRED_BINDINGS))
        self.assertEqual(gate.inspect_rust(
            '/// Removed ' + names + '\n'
            'fn signature(value: Object) { value.getattr("__code__"); }\n'
            '#[cfg(test)] mod tests { fn drawer_bindings() {} }\n'
        ), [])
        self.assertEqual(gate.inspect_python(
            '\"\"\"Removed ' + names + '\"\"\"\n'
            '# ' + names + '\n'
            'def bind_signature(callback):\n    return callback.__code__\n'
        ), [])

    def test_comments_tests_traversal_and_numeric_semantics_are_allowed(self):
        self.assertEqual(gate.inspect_rust('''
            // std::env::var("PYTHONHASHSEED")
            /* outer /* inner */ std::env::var("PYTHONWARNINGS") */
            const DESCRIPTION: &str = "PYTHONHASHSEED";
            fn __traverse__(&self) { visit.call(&self.value); }
            fn calendar() { std::env::var_os("PYTHONTZPATH"); }
            fn numeric(a: f64, b: f64) -> f64 { a.rem_euclid(b).round_ties_even() }
            #[cfg(test)] mod tests { fn fixture() { std::env::var("PYTHONUTF8"); } }
        '''), [])
        self.assertEqual(gate.inspect_python('''
"""PYTHONHASHSEED and requests_cache are historical descriptions."""
import os
path = os.environ.get("PYTHONTZPATH")
# os.getenv("PYTHONUTF8")
def __traverse__(self, visit):
    return visit(self.value)
def numeric(a, b):
    return round(a % b)
'''), [])

    def test_comments_cannot_hide_neighboring_environment_reads(self):
        for prefix in (
            'let url = "https://example.invalid/* no comment */";',
            'let raw = r##"#[cfg(test)] mod x { } // not a comment"##;',
            '/* nested /* comment */ done */',
        ):
            with self.subTest(prefix=prefix):
                self.assertEqual(len(gate.inspect_rust(
                    prefix + ' std::env::var("PYTHONHASHSEED");'
                )), 1)

    def test_banner_literal_is_rejected_but_licenses_and_docs_are_not_scanned(self):
        banner = gate.BANNER + " legacy provider"
        self.assertEqual(gate.inspect_rust('const OLD: &str = "' + banner + '";'),
                         ["retired cold-import banner"])
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            (root / "docs").mkdir()
            (root / "docs/history.md").write_text(banner)
            (root / "COPYING").write_text(banner)
            (root / "src/foundation").mkdir(parents=True)
            (root / "src/foundation/unicode_escape_NOTICE.txt").write_text(banner)
            (root / "src/foundation/unicode_escape").mkdir()
            (root / "src/foundation/unicode_escape/NOTICE.txt").write_text(banner)
            (root / "tests").mkdir()
            (root / "tests/old.py").write_text('import requests_cache')
            self.assertEqual(gate.check(root), [])

    def test_direct_dependencies_and_renamed_fork_are_rejected(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            cargo = root / "Cargo.toml"
            cargo.write_text('[dependencies]\nold = { package="unicode_names2", version="1" }\n')
            self.assertEqual(gate.inspect_dependencies(cargo),
                             ["retired direct dependency: unicode_names2"])
            cargo.write_text('[dependencies]\nureq = { path="../../vendor/ureq-2.12.1" }\n')
            self.assertEqual(gate.inspect_dependencies(cargo),
                             ["retired local HTTP fork dependency"])
            cargo.write_text('[dependencies]\nureq = { version="=2.12.1", features=["tls"] }\n')
            self.assertEqual(gate.inspect_dependencies(cargo), [])
            cargo.write_text('[dev-dependencies]\nrequests = "1"\n')
            self.assertEqual(gate.inspect_dependencies(cargo), [])
            (root / "Cargo.lock").write_text('[[package]]\nname="siphasher"\nversion="1"\n')
            self.assertEqual(gate.check(root), [])
            project = root / "pyproject.toml"
            project.write_text('[project]\ndependencies=["requests_cache>=1"]\n')
            self.assertEqual(gate.inspect_dependencies(project),
                             ["retired direct dependency: requests-cache"])
            for dependency in ("svg-polish", "pyerfa"):
                with self.subTest(dependency=dependency):
                    project.write_text('[project]\ndependencies=["' + dependency + '"]\n')
                    self.assertEqual(gate.inspect_dependencies(project),
                                     ["retired direct dependency: " + dependency])

    def test_gate_reports_bad_source_and_does_not_import_application(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            package = root / "python/kerykeion"
            package.mkdir(parents=True)
            (package / "__init__.py").write_text('raise AssertionError("must not execute")\n')
            self.assertEqual(gate.check(root), [])
            (package / "bad.py").write_text('def broken(:\n')
            self.assertEqual(len(gate.check(root)), 1)
            self.assertIn("cannot inspect source", gate.check(root)[0])


if __name__ == "__main__":
    unittest.main()
