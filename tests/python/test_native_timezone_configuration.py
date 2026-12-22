"""Isolated public timezone configuration and immutable package discovery."""

import subprocess
import sys
import textwrap
import unittest


class NativeTimezoneConfigurationTests(unittest.TestCase):
    def child(self, source):
        result = subprocess.run(
            [sys.executable, "-I", "-B", "-c", textwrap.dedent(source)],
            capture_output=True, text=True, timeout=30,
        )
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_absent_package_is_discovered_once_per_process(self):
        self.child('''
            import sys
            from kerykeion import _native
            class Missing:
                attempts = 0
                def find_spec(self, name, *args):
                    if name == "tzdata":
                        self.attempts += 1
                        raise ModuleNotFoundError("fixture missing package", name="tzdata")
            finder = Missing()
            sys.modules.pop("tzdata", None)
            sys.meta_path.insert(0, finder)
            for _ in range(2):
                _native.host_timezone_probe(key="UTC")
            assert finder.attempts == 1, "package absence must be retained"
        ''')

    def test_package_location_is_retained_while_public_tzpath_stays_live(self):
        self.child('''
            import shutil
            import sys
            import tempfile
            import types
            import zoneinfo
            from pathlib import Path
            from kerykeion import _native
            host = Path(zoneinfo.TZPATH[0])
            with tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                first, second, override = (root / name for name in ("first", "second", "host"))
                for path, key in ((first / "zoneinfo", "UTC"),
                                  (second / "zoneinfo", "Europe/Rome"),
                                  (override, "Europe/Rome")):
                    path.mkdir(parents=True)
                    shutil.copyfile(host / key, path / "UTC")
                package = types.ModuleType("tzdata")
                package.__file__ = str(first / "__init__.py")
                sys.modules["tzdata"] = package
                zoneinfo.reset_tzpath([])
                initial = _native.host_timezone_probe(key="UTC")
                package.__file__ = str(second / "__init__.py")
                retained = _native.host_timezone_probe(key="UTC")
                assert initial["seconds"] == retained["seconds"] == 0
                assert initial["path"] == retained["path"] == str(first / "zoneinfo/UTC")
                zoneinfo.reset_tzpath([str(override)])
                changed = _native.host_timezone_probe(key="UTC")
                assert changed["path"] == str(override / "UTC")
                assert changed["seconds"] == 3600
                assert changed["package_fallback"] == str(first / "zoneinfo")
        ''')

    def test_unrelated_import_failures_propagate_without_caching_absence(self):
        for error in ('ImportError("fixture package import failed")',
                      'ModuleNotFoundError("fixture dependency missing", name="tzdata_fixture_dependency")'):
            with self.subTest(error=error):
                self.child('''
                    import sys
                    from kerykeion import _native
                    expected = ERROR
                    class Broken:
                        def find_spec(self, name, *args):
                            if name == "tzdata":
                                raise expected
                    sys.modules.pop("tzdata", None)
                    finder = Broken()
                    sys.meta_path.insert(0, finder)
                    try:
                        _native.host_timezone_probe(key="UTC")
                    except ImportError as actual:
                        assert actual is expected
                    else:
                        raise AssertionError("unrelated resource import error was hidden")
                    sys.meta_path.remove(finder)
                    _native.host_timezone_probe(key="UTC")
                '''.replace("ERROR", error))


if __name__ == "__main__":
    unittest.main()
