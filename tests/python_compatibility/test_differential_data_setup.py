"""Offline public setup output and license workflow against Source 6.0.3."""
from __future__ import annotations

import contextlib
import inspect
import io
import json
import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from compatibility_paths import prepare_differential_candidate, real_backend, SOURCE_PYTHON, SOURCE_REPOSITORY, SOURCE_ROOT

ROOT = Path(__file__).resolve().parents[2]
MAIN_FILES = ('seas_18.se1', 'semo_18.se1', 'sepl_18.se1', 'sefstars.txt')
ASTEROIDS = (('ast136', 's136108s.se1'), ('ast136', 's136199s.se1'),
             ('ast136', 's136472s.se1'), ('ast28', 'se28978s.se1'),
             ('ast50', 'se50000s.se1'), ('ast90', 'se90377s.se1'), ('ast90', 'se90482s.se1'))


def snapshot():
    import kerykeion.swisseph_setup as package
    from kerykeion.swisseph_setup import download
    from tools.rust_core.differential import exception

    output = {'exports': package.__all__, 'logger': download.logger.name}
    for name in ('download_swisseph_data', 'main'):
        fn = getattr(download, name)
        output['declaration/' + name] = [str(inspect.signature(fn)), inspect.getdoc(fn), getattr(package, name) is fn]
    def populate(target, asteroid_count):
        for name in MAIN_FILES:
            (target / name).write_bytes(b'fixture')
        for folder, name in ASTEROIDS[:asteroid_count]:
            (target / folder).mkdir(parents=True, exist_ok=True)
            (target / folder / name).write_bytes(b'fixture')
    for count, skip in ((0, False), (2, False), (7, False), (0, True), (7, True)):
        with tempfile.TemporaryDirectory() as directory:
            target = Path(directory)
            populate(target, count)
            stdout = io.StringIO()
            with contextlib.redirect_stdout(stdout):
                result = download.download_swisseph_data(target, skip_asteroids=skip)
            output['download/' + repr((count, skip))] = [
                [[key, [item.replace(str(target), '<target>') for item in values]] for key, values in result.items()],
                stdout.getvalue().replace(str(target), '<target>'),
            ]
    for label, args, answer in (
        ('yes', ['--yes', '--skip-asteroids'], ''),
        ('accept', ['--skip-asteroids'], 'Yes\n'),
        ('cancel', [], 'n\n'),
        ('eof', [], ''),
    ):
        with tempfile.TemporaryDirectory() as directory:
            target = Path(directory) / 'data'
            if label in ('yes', 'accept'):
                target.mkdir()
                populate(target, 0)
            stdout = io.StringIO()
            with patch.object(sys, 'argv', ['setup', '--target', str(target), *args]), \
                    patch.object(sys, 'stdin', io.StringIO(answer)), contextlib.redirect_stdout(stdout):
                try:
                    result = download.main()
                except SystemExit as error:
                    outcome = ['exit', error.code]
                except Exception as error:
                    outcome = ['error', exception(error)]
                else:
                    outcome = ['return', result]
            output['main/' + label] = [outcome, stdout.getvalue().replace(str(target), '<target>'), target.exists()]
    return output


class DataSetupDifferential(unittest.TestCase):
    def test_public_offline_setup_matches_reference(self):
        sys.path.insert(0, str(ROOT))
        from tools.rust_core.differential import run_children
        commands = {
            'source': [str(SOURCE_PYTHON), '-B', str(Path(__file__).resolve()), '--snapshot', str(SOURCE_ROOT)],
            'candidate': [sys.executable, '-B', str(Path(__file__).resolve()), '--snapshot'],
        }
        result = run_children(commands, dict(os.environ, KERYKEION_BACKEND=real_backend()), parallel=False)
        source, candidate = [json.loads(result[name]) for name in ('source', 'candidate')]
        from documentation_additions_support import expected_product_wording

        for function in ("download_swisseph_data", "main"):
            declaration = source["declaration/" + function]
            declaration[1] = expected_product_wording(f"swisseph_setup/download.py:{function}", declaration[1])
        self.assertEqual(set(source), set(candidate))
        for name in source:
            with self.subTest(case=name):
                self.assertEqual(source[name], candidate[name])


if __name__ == '__main__':
    if len(sys.argv) > 1 and sys.argv[1] == '--snapshot':
        sys.path.insert(0, str(ROOT))
        if len(sys.argv) > 2:
            from tools.rust_core.differential import verify_source
            source = Path(sys.argv[2])
            verify_source(source, SOURCE_REPOSITORY)
            sys.path.insert(0, str(source))
        else:
            prepare_differential_candidate()
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            value = snapshot()
        print(json.dumps(value, ensure_ascii=False))
    else:
        unittest.main()
