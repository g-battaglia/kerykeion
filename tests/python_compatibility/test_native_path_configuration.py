"""Installed ephemeris data-path, configuration, and logging behavior."""

import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from compatibility_paths import INTEGRATION_DATA_ROOT


class NativeJplLocalSpkPathTests(unittest.TestCase):
    """The public local scan does not acquire a main kernel or run astronomy."""

    def test_lazy_local_spk_registration_keeps_same_owner_and_raw_path(self):
        code = r'''
from pathlib import Path
import logging
import os
import sys
import tempfile

root, data = map(Path, sys.argv[1:])
main, scan = root / 'main', root / 'scan'
main.mkdir()
scan.mkdir()
kernel = main / 'de440.bsp'
kernel.symlink_to(data / kernel.name)
(scan / '2060.bsp').symlink_to(data / 'spk/2060_2305447_2634166.bsp')
(scan / 'broken.bsp').write_bytes(b'not an SPK')
os.environ.update(LIBEPHEMERIS_DATA_DIR=str(main), LIBEPHEMERIS_EPHEMERIS=str(kernel))
from kerykeion.ephemeris_backend import backend
owner = backend.ephe
assert owner.get_calc_mode() == 'skyfield'
assert owner.data_identity()['data_path'] is None

class Records(logging.Handler):
    def emit(self, record):
        records.append(record.getMessage())

records = []
logger = logging.getLogger('libephemeris')
logger.setLevel(logging.DEBUG)
logger.addHandler(Records())

def missing(body, day=2451545., message=None):
    try:
        owner.calc_ut(day, body, 258)
    except owner.SPKRequiredError as error:
        if message is None:
            message = f'SPK kernel required for body {body} (strict precision mode)'
        assert type(error) is owner.SPKRequiredError is backend.SPKRequiredError
        assert isinstance(error, owner.DataNotFoundError)
        assert error.args == (message,) and str(error) == message
        assert repr(error) == f'SPKRequiredError({message!r})'
        assert (error.message, error.body_id, error.body_name) == (message, body, None)
        assert error.__cause__ is error.__context__ is None
    else:
        raise AssertionError('an unregistered body unexpectedly served')

hint = owner.SPKRequiredError.for_body(15, 'Chiron', '2060')
assert hint.body_id == 15 and hint.body_name == 'Chiron'
assert str(hint) == ('SPK kernel required for Chiron in strict precision mode. '
                     'Download and register Horizons target 2060.')
sun = owner.calc_ut(2451545., 0, 258)
assert owner.data_identity()['data_path'] == str(kernel)
missing(15)
missing(17)
assert owner.set_ephe_path(scan) is None and owner.ephe_path == str(scan)
assert owner.data_identity()['data_path'] is None
assert owner.calc_ut(2451545., 0, 258) == sun
chiron = owner.calc_ut(2451545., 15, 258)
missing(17)
assert owner.set_ephe_path(scan) is None
assert owner.calc_ut(2451545., 15, 258) == chiron
assert owner.set_ephe_path(None) is None
assert owner.calc_ut(2451545., 0, 258) == sun
assert owner.calc_ut(2451545., 15, 258) == chiron
outside = 'SPK kernel registered for body 15 does not cover JD 2299161.0 TT (strict precision mode)'
missing(15, 2299161., outside)

# Closing releases the SDK registry. Reopening must rescan the retained path,
# even when an equal-path setter would otherwise be a no-op.
owner.set_ephe_path(scan)
owner.close()
owner.reopen()
assert owner.ephe_path == str(scan) and owner.data_identity()['data_path'] is None
assert owner.calc_ut(2451545., 15, 258) == chiron
missing(15, 2299161., outside)
owner.set_ephe_path(scan)
assert owner.calc_ut(2451545., 15, 258) == chiron

# A change while closed must not restore registrations from the old directory.
owner.close()
owner.set_ephe_path(main)
owner.reopen()
assert owner.ephe_path == str(main)
missing(15)
assert owner.calc_ut(2451545., 0, 258) == sun

# Verify the actual filename, not just equal coordinates from the default DE440.
selected = main / 'selected.bsp'
selected.symlink_to(data / kernel.name)
owner.set_jpl_file(str(selected))
for _ in range(2):
    assert owner.data_identity()['data_path'] is None
    assert owner.calc_ut(2451545., 0, 258) == sun
    assert owner.data_identity()['data_path'] == str(selected)
    owner.close()
    owner.reopen()
assert records == [], records
assert 'libephemeris' not in sys.modules
'''
        data = INTEGRATION_DATA_ROOT
        self.assertEqual((data / "de440.bsp").stat().st_size, 119_799_808)
        self.assertTrue((data / "spk/2060_2305447_2634166.bsp").is_file())
        env = {key: value for key, value in os.environ.items()
               if not key.startswith(("KERYKEION_", "LIBEPHEMERIS_"))}
        with tempfile.TemporaryDirectory() as directory:
            env.update(HOME=directory, KERYKEION_BACKEND="libephemeris", KERYKEION_LEB_MODE="skyfield",
                       LIBEPHEMERIS_NETWORK_POLICY="sealed", LIBEPHEMERIS_AUTO_SPK="false",
                       LIBEPHEMERIS_CONFIG=str(Path(directory) / "absent.toml"),
                       LIBEPHEMERIS_ENV_FILE=str(Path(directory) / "absent.env"))
            result = subprocess.run(
                [sys.executable, "-I", "-B", "-c", code, directory, str(data)],
                env=env, capture_output=True, text=True, timeout=30,
            )
            self.assertEqual(result.returncode, 0, result.stderr)

    def test_local_discovery_keeps_errors_log_context_and_close_boundary(self):
        code = r"""
import logging
from pathlib import Path
import tempfile
from kerykeion.ephemeris_backend import backend

handle = backend.ephe
assert handle.get_calc_mode() == 'skyfield'
records = []

class Recorder(logging.Handler):
    def emit(self, record):
        records.append(record.getMessage())

logger = logging.getLogger('libephemeris')
logger.setLevel(logging.DEBUG)
logger.addHandler(Recorder())
with tempfile.TemporaryDirectory(prefix='kerykeion-spk-close-') as directory:
    Path(directory, 'broken.bsp').write_bytes(b'owned malformed SPK fixture')
    assert handle.set_ephe_path(Path(directory)) is None
    assert handle.ephe_path == directory
    assert handle.data_identity()['data_path'] is None

    # Both 6.1.1 and the native handle convert the input before discovery.
    # A conversion failure is not a recoverable error scanning a directory.
    for error_type in (ImportError, OSError, ValueError, RuntimeError):
        failure = error_type('original local path callback')
        failure.add_note('original path note')
        observed = []

        class Input:
            def __fspath__(self):
                observed.append(handle.ephe_path)
                raise failure

        try:
            handle.set_ephe_path(Input())
        except error_type as error:
            assert error is failure
            assert error.__notes__ == ['original path note', "while processing 'path'"]
        else:
            raise AssertionError('path conversion error was swallowed')
        assert observed == [directory]
        assert handle.ephe_path == directory
        assert records == [], records

    assert handle.close() is None and handle.is_closed
    try:
        handle.data_identity()
    except backend.EpheSessionClosedError:
        pass
    else:
        raise AssertionError('closed owner exposed a live data identity')
    handle.reopen()
    assert not handle.is_closed and handle.ephe_path == directory
    assert handle.data_identity()['data_path'] is None
"""
        env = dict(os.environ)
        # The runner's bound LEB image cannot serve the local SPK provider.
        # Select Skyfield before import, just as in the local registration test.
        env.pop("KERYKEION_LEB_FILE", None)
        env.pop("KERYKEION_LEB_CONFIG", None)
        env.update(KERYKEION_BACKEND="libephemeris", KERYKEION_LEB_MODE="skyfield")
        result = subprocess.run(
            [sys.executable, "-I", "-B", "-c", code],
            env=env,
            capture_output=True,
            text=True,
            timeout=60,
        )
        self.assertEqual(result.returncode, 0, result.stderr)


class NativeLocalSpkLoggingInitializationTests(unittest.TestCase):
    """Check logger initialization and native warnings without importing a Python engine."""

    def test_first_local_discovery_log_initializes_once_with_captured_level(self):
        code = r'''
import hashlib
import logging
import os
from pathlib import Path
import sys

root, data = map(Path, sys.argv[1:3])
primary = root / 'base_core.leb2'
if sys.argv[3] == 'companion':
    primary.symlink_to(data / 'leb/base_core.leb2')
    with primary.open('rb') as stream:
        digest = hashlib.file_digest(stream, 'sha256').hexdigest()
    assert digest == 'b891de02f82b68346046da67389fd3713aa81ab299287c632cb20cc396397964', digest
    bad = root / 'base_asteroids.leb2'
else:
    bad = primary
bad.write_bytes(b'not an image')
(root / 'de440.bsp').symlink_to(data / 'de440.bsp')
os.environ['LIBEPHEMERIS_LEB'] = str(primary)
os.environ['LIBEPHEMERIS_EPHEMERIS'] = str(root / 'de440.bsp')
from kerykeion.ephemeris_backend import backend
logger = logging.getLogger('libephemeris')
assert logger.level == logging.DEBUG
assert len(logger.handlers) == 1

class Handler(logging.Handler):
    def emit(self, row):
        rows.append((row.name, row.levelname, row.getMessage()))

rows = []
logging.getLogger().addHandler(Handler())
values, flags = backend.ephe.calc_ut(2451545., 0, 258)
assert len(values) == 6 and flags == 258
expected = ('libephemeris_core.config', 'WARNING',
            f'Failed to open optional LEB {bad}: corrupt LEB LEB header at byte 0')
# A manifest-matched primary guards its optional companions. An unreadable
# primary in auto mode instead emits a warning on each acquisition attempt.
if bad == primary:
    assert rows == [expected, expected], rows
else:
    assert rows == [], rows
assert len(logger.handlers) == 1
assert 'libephemeris' not in sys.modules
'''
        data = INTEGRATION_DATA_ROOT
        env = {key: value for key, value in os.environ.items()
               if not key.startswith(("KERYKEION_", "LIBEPHEMERIS_"))}
        for case in ("companion", "primary"):
            with self.subTest(case=case), tempfile.TemporaryDirectory() as directory:
                env.update(HOME=directory, KERYKEION_BACKEND="libephemeris", KERYKEION_LEB_MODE="auto",
                           LIBEPHEMERIS_NETWORK_POLICY="sealed", LIBEPHEMERIS_LOG_LEVEL="debug",
                           LIBEPHEMERIS_DATA_DIR=directory, LIBEPHEMERIS_CONFIG=str(Path(directory) / "absent.toml"),
                           LIBEPHEMERIS_ENV_FILE=str(Path(directory) / "absent.env"))
                result = subprocess.run(
                    [sys.executable, "-I", "-B", "-c", code, directory, str(data), case],
                    env=env, capture_output=True, text=True, timeout=20,
                )
                self.assertEqual(result.returncode, 0, result.stderr)

    def test_vendor_log_level_uses_initial_config_search_and_snapshot(self):
        code = r'''
import importlib
import logging
import os
from pathlib import Path
import sys
import tempfile

case = sys.argv[1]
with tempfile.TemporaryDirectory(prefix='kerykeion-log-level-') as directory:
    root = Path(directory)
    project, home = root / 'project', root / 'home'
    project.mkdir()
    (home / '.libephemeris').mkdir(parents=True)
    project_config = project / 'libephemeris-config.toml'
    home_config = home / '.libephemeris' / 'config.toml'
    explicit = root / 'explicit.toml'
    project_config.write_text('[libephemeris]\nlog_level = "INFO"\n')
    home_config.write_text('[libephemeris]\nlog_level = "DEBUG"\n')
    explicit.write_text('[libephemeris]\nlog_level = " error "\n')
    os.chdir(project)
    os.environ.update(HOME=str(home), LIBEPHEMERIS_LOG_LEVEL='invalid',
                      LIBEPHEMERIS_ENV_FILE=str(root / 'absent.env'))
    expected = logging.INFO
    if case == 'explicit':
        os.environ['LIBEPHEMERIS_CONFIG'] = ' ' + str(explicit) + ' '
        expected = logging.ERROR
    elif case == 'missing_explicit':
        os.environ['LIBEPHEMERIS_CONFIG'] = str(root / 'missing.toml')
        expected = logging.WARNING
    elif case == 'home':
        project_config.unlink()
        expected = logging.DEBUG
    elif case == 'wrong_type':
        project_config.write_text('[libephemeris]\nlog_level = 10\n')
        expected = logging.WARNING
    elif case == 'environment':
        os.environ['LIBEPHEMERIS_LOG_LEVEL'] = ' critical '
        expected = logging.CRITICAL
    elif case == 'dotenv':
        dotenv = root / 'owned.env'
        dotenv.write_text('LIBEPHEMERIS_LOG_LEVEL=" debug " # from dotenv\n')
        os.environ['LIBEPHEMERIS_ENV_FILE'] = str(dotenv)
        os.environ.pop('LIBEPHEMERIS_LOG_LEVEL')
        expected = logging.DEBUG

    logger = logging.getLogger('libephemeris')
    existing = logging.NullHandler()
    logger.addHandler(existing)
    from kerykeion.ephemeris_backend import backend
    assert logger.level == expected and logger.propagate is False
    assert len(logger.handlers) == 2 and logger.handlers[0] is existing
    handler = logger.handlers[1]
    assert type(handler) is logging.StreamHandler
    assert handler.level == expected and handler.stream is sys.stderr
    record = logging.LogRecord('libephemeris', logging.INFO, '', 1, '%s=%s', ('a', 'b'), None)
    assert handler.format(record) == '[libephemeris] INFO: a=b'

    # Later calls and a facade reload preserve the same logger and caller edits.
    os.environ['LIBEPHEMERIS_LOG_LEVEL'] = 'CRITICAL'
    logger.setLevel(logging.ERROR)
    handler.setLevel(logging.WARNING)
    backend.ephe.get_precision_tier()
    importlib.reload(backend)
    assert logger.handlers == [existing, handler]
    assert logger.level == logging.ERROR and handler.level == logging.WARNING
    assert 'libephemeris' not in sys.modules
'''
        env = {key: value for key, value in os.environ.items()
               if not key.startswith(("KERYKEION_", "LIBEPHEMERIS_"))}
        env.update(KERYKEION_BACKEND="libephemeris", KERYKEION_LEB_MODE="horizons")
        for case in ("project", "home", "explicit", "missing_explicit", "wrong_type",
                     "environment", "dotenv"):
            with self.subTest(case=case):
                result = subprocess.run(
                    [sys.executable, "-I", "-B", "-c", code, case],
                    env=env, capture_output=True, text=True, timeout=20,
                )
                self.assertEqual(result.returncode, 0, result.stderr)




class NativeVendorDotenvTests(unittest.TestCase):
    """Import preprocessing follows the pinned stdlib-only vendor contract."""

    def run_child(self, code, *arguments):
        env = dict(os.environ)
        env.update(KERYKEION_BACKEND="libephemeris", KERYKEION_LEB_MODE="skyfield")
        result = subprocess.run(
            [sys.executable, "-I", "-B", "-c", code, *arguments],
            env=env,
            capture_output=True,
            text=True,
            timeout=20,
        )
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_dotenv_precedes_config_and_logging_and_is_not_reloaded(self):
        self.run_child(r'''
import importlib
import logging
import os
from pathlib import Path
import sys
import tempfile

for key in tuple(os.environ):
    if key.startswith('LIBEPHEMERIS_'):
        os.environ.pop(key)
os.environ.pop('KERYKEION_LEB_FILE', None)
os.environ.pop('KERYKEION_LEB_CONFIG', None)
os.environ.pop('KERYKEION_DOTENV_UNRELATED', None)
with tempfile.TemporaryDirectory(prefix='kerykeion-dotenv-snapshot-') as directory:
    root = Path(directory)
    os.chdir(root)
    os.environ['HOME'] = str(root)
    dotenv = root / 'owned.env'
    config = root / 'owned # data.toml'
    config.write_text('[libephemeris]\nprecision = "base"\nlog_level = "ERROR"\n')
    os.environ['LIBEPHEMERIS_ENV_FILE'] = ' ' + str(dotenv) + ' '
    os.environ['LIBEPHEMERIS_LOG_LEVEL'] = 'info'
    dotenv.write_text(
        f'# comment\nmalformed line\n  export LIBEPHEMERIS_CONFIG = "{config}" # trailing comment\n'
        "LIBEPHEMERIS_LOG_LEVEL='debug'\nKERYKEION_DOTENV_UNRELATED=do not export\n"
    )

    from kerykeion.ephemeris_backend import backend

    logger = logging.getLogger('libephemeris')
    assert logger.level == logging.INFO and not logger.propagate
    assert backend.ephe.get_precision_tier() == 'base'
    assert backend.ephe.get_calc_mode() == 'skyfield'
    assert os.environ['LIBEPHEMERIS_LOG_LEVEL'] == 'info'
    assert os.environ.get('KERYKEION_DOTENV_UNRELATED') is None
    handlers = tuple(logger.handlers)

    dotenv.write_text('LIBEPHEMERIS_PRECISION=extended\nLIBEPHEMERIS_LOG_LEVEL=critical\n')
    config.write_text('[libephemeris]\nprecision = "medium"\nlog_level = "WARNING"\n')
    del os.environ['LIBEPHEMERIS_LOG_LEVEL']
    os.environ['KERYKEION_LEB_MODE'] = 'leb'
    importlib.reload(backend)
    assert backend.ephe.get_precision_tier() == 'base'
    assert backend.ephe.get_calc_mode() == 'leb'
    assert backend.ephe.get_network_policy() == 'sealed'
    assert logger.level == logging.INFO and tuple(logger.handlers) == handlers
    assert 'libephemeris' not in sys.modules
''')

    def test_dotenv_discovery_and_read_errors_preserve_import_boundary(self):
        code = r'''
import os
from pathlib import Path
import sys
import tempfile

case = sys.argv[1]
for key in tuple(os.environ):
    if key.startswith(("KERYKEION_", "LIBEPHEMERIS_")):
        os.environ.pop(key)
os.environ.update(KERYKEION_BACKEND="libephemeris", KERYKEION_LEB_MODE="horizons")
with tempfile.TemporaryDirectory(prefix='kerykeion-dotenv-discovery-') as directory:
    root = Path(directory)
    project = root / 'project'
    home = root / 'home'
    project.mkdir()
    (home / '.libephemeris').mkdir(parents=True)
    os.chdir(project)
    os.environ['HOME'] = str(home)
    os.environ['LIBEPHEMERIS_CONFIG'] = str(root / 'absent.toml')
    (project / '.env').write_text('LIBEPHEMERIS_PRECISION=base\n')
    (home / '.libephemeris' / '.env').write_text('LIBEPHEMERIS_PRECISION=extended\n')
    explicit = root / 'explicit.env'
    explicit.write_text('LIBEPHEMERIS_PRECISION=base\n')
    expected = 'base'
    if case == 'explicit':
        os.environ['LIBEPHEMERIS_ENV_FILE'] = ' ' + str(explicit) + ' '
        (project / '.env').write_text('LIBEPHEMERIS_PRECISION=extended\n')
    elif case == 'home':
        (project / '.env').unlink()
        expected = 'extended'
    elif case in ('missing_explicit', 'invalid_utf8', 'unreadable'):
        if case == 'invalid_utf8':
            explicit.write_bytes(b'\xff')
        elif case == 'unreadable':
            explicit.unlink()
            explicit.mkdir()
        else:
            explicit = root / 'missing.env'
        os.environ['LIBEPHEMERIS_ENV_FILE'] = str(explicit)
        expected = 'medium'
    elif case == 'process':
        os.environ['LIBEPHEMERIS_PRECISION'] = 'extended'
        expected = 'extended'
    else:
        assert case == 'project'
    from kerykeion.ephemeris_backend import backend
    assert backend.ephe.get_precision_tier() == expected
    assert backend.ephe.get_calc_mode() == 'horizons'
    assert 'libephemeris' not in sys.modules
'''
        for case in ("project", "home", "explicit", "missing_explicit",
                     "invalid_utf8", "unreadable", "process"):
            with self.subTest(case=case):
                self.run_child(code, case)



class NativeCanonicalTomlPrecisionTests(unittest.TestCase):
    """The actual Python setup owner consumes its cached canonical tier."""

    def test_cached_toml_precision_preserves_setup_precedence_and_actual_tier(self):
        code = r'''
import os
from pathlib import Path
import sys
import tempfile

case = sys.argv[1]
with tempfile.TemporaryDirectory(prefix='kerykeion-canonical-tier-') as directory:
    root = Path(directory)
    os.chdir(root)
    os.environ['HOME'] = str(root)
    canonical = root / 'canonical.toml'
    dotenv = root / 'owned.env'
    os.environ['LIBEPHEMERIS_ENV_FILE'] = str(dotenv)
    value = {'unknown': '"unknown"', 'wrong_type': '7'}.get(case, '"base"')
    canonical.write_text(f'[libephemeris]\nprecision = {value}\n', encoding='utf8')
    if case == 'dotenv':
        dotenv.write_text(f'LIBEPHEMERIS_CONFIG={canonical}\nLIBEPHEMERIS_PRECISION=extended\n')
    else:
        os.environ['LIBEPHEMERIS_CONFIG'] = str(canonical)
    if case == 'invalid_env':
        os.environ['LIBEPHEMERIS_PRECISION'] = 'invalid'
    from kerykeion.ephemeris_backend import backend
    owner = backend.ephe
    assert owner.selected_backend == 'leb' and owner.current_config is None
    assert 'libephemeris' not in sys.modules
    canonical.write_text('[libephemeris]\nprecision = "extended"\n', encoding='utf8')
    if case == 'live_env':
        os.environ['LIBEPHEMERIS_PRECISION'] = 'medium'
    elif case == 'dotenv':
        dotenv.write_text('LIBEPHEMERIS_PRECISION=medium\n')
    expected = {'unknown': 'medium', 'wrong_type': 'medium', 'dotenv': 'extended'}.get(case, 'base')
    assert owner.get_precision_tier() == expected
    assert owner.get_calc_mode() == 'horizons'
    inventory = owner.get_leb_inventory()
    assert not inventory['ready'] and inventory['files'] == []
    owner.close()
    owner.reopen()
    assert owner.get_precision_tier() == expected
    assert 'libephemeris' not in sys.modules
'''
        env = {key: value for key, value in os.environ.items()
               if not key.startswith(("KERYKEION_", "LIBEPHEMERIS_"))}
        env.update(KERYKEION_BACKEND="libephemeris", KERYKEION_LEB_MODE="horizons")
        for case in ("cached", "live_env", "invalid_env", "dotenv", "unknown", "wrong_type"):
            with self.subTest(case=case):
                result = subprocess.run(
                    [sys.executable, "-I", "-B", "-c", code, case],
                    env=env, capture_output=True, text=True, timeout=20,
                )
                self.assertEqual(result.returncode, 0, result.stderr)


class NativeCanonicalTomlDataDirectoryTests(unittest.TestCase):
    """Cached canonical roots reach the same no-query native setup owner."""

    def test_cached_data_directory_reaches_native_setup_and_reopen(self):
        code = r'''
import json
import os
from pathlib import Path
import sys
import tempfile

case, image = sys.argv[1], Path(sys.argv[2])
with tempfile.TemporaryDirectory(prefix='kerykeion-canonical-data-') as directory:
    root = Path(directory).resolve()
    os.chdir(root)
    os.environ['HOME'] = str(root)
    os.environ['LIBEPHEMERIS_ENV_FILE'] = str(root / 'absent.env')
    canonical = root / 'canonical.toml'
    value = {'wrong_type': 7, 'empty': '', 'tilde': '~/cached-root'}.get(case, './cached-root')
    canonical.write_text('[libephemeris]\nprecision = "base"\ndata_dir = ' + json.dumps(value) + '\n')
    os.environ['LIBEPHEMERIS_CONFIG'] = str(canonical)
    from kerykeion.ephemeris_backend import backend
    owner = backend.ephe
    canonical.write_text('[libephemeris]\nprecision = "extended"\ndata_dir = "./changed-root"\n')
    expected = root / ('environment-root' if case == 'live_env' else
                       '.libephemeris' if case in {'wrong_type', 'empty'} else 'cached-root') / 'leb'
    arguments = {}
    if case == 'live_env':
        os.environ['LIBEPHEMERIS_DATA_DIR'] = '  ./environment-root  '
    elif case == 'blank_env':
        os.environ['LIBEPHEMERIS_DATA_DIR'] = ' \t '
    elif case == 'explicit':
        os.environ['LIBEPHEMERIS_DATA_DIR'] = str(root / 'environment-root')
        expected = root / 'explicit'
        arguments['directory'] = expected
    elif case == 'adapter_file':
        adapter = root / 'adapter.toml'
        adapter.write_text('precision = "base"\n')
        arguments['toml_file'] = adapter
    expected.mkdir(parents=True)
    for asset in sorted(image.parent.glob('base_*.leb2')):
        (expected / asset.name).symlink_to(asset)
    owner.select_leb_setup(**arguments)
    inventory = owner.get_leb_inventory()
    assert owner.get_precision_tier() == 'base'
    assert owner.data_identity()['data_path'] == str(expected)
    assert len(inventory['files']) == 4 and all(Path(p).parent == expected for p in inventory['files'])
    position = owner.calc_ut(2451545., 0)
    os.environ['LIBEPHEMERIS_DATA_DIR'] = str(root / 'changed-environment-root')
    owner.close()
    owner.reopen()
    assert owner.data_identity()['data_path'] == str(expected)
    assert owner.get_leb_inventory() == inventory
    assert owner.calc_ut(2451545., 0) == position
    assert 'libephemeris' not in sys.modules
'''
        image = Path(os.environ["KERYKEION_LEB_FILE"]).resolve(strict=True)
        env = {key: value for key, value in os.environ.items()
               if not key.startswith(("KERYKEION_", "LIBEPHEMERIS_"))}
        env.update(KERYKEION_BACKEND="libephemeris", KERYKEION_LEB_MODE="leb")
        for case in ("cached", "live_env", "blank_env", "explicit", "adapter_file",
                     "wrong_type", "empty", "tilde"):
            with self.subTest(case=case):
                result = subprocess.run(
                    [sys.executable, "-I", "-B", "-c", code, case, str(image)],
                    env=env, capture_output=True, text=True, timeout=20,
                )
                self.assertEqual(result.returncode, 0, result.stderr)



class NativeVendorDefaultDataDirectoryTests(unittest.TestCase):
    """The vendor default is captured at import and expanded at later use."""

    def test_default_data_directory_keeps_import_home_and_relative_path(self):
        code = r'''
import os
from pathlib import Path
import sys
import tempfile

relative = sys.argv[1] == 'relative'
image = Path(sys.argv[2])
with tempfile.TemporaryDirectory(prefix='kerykeion-default-data-') as directory:
    root = Path(directory).resolve()
    initial, later = root / 'initial', root / 'later'
    initial.mkdir()
    later.mkdir()
    os.chdir(initial)
    os.environ['HOME'] = 'relative-home' if relative else str(root / 'first-home')
    os.environ['LIBEPHEMERIS_CONFIG'] = str(root / 'owned.toml')
    os.environ['LIBEPHEMERIS_ENV_FILE'] = str(root / 'absent.env')
    (root / 'owned.toml').write_text('[libephemeris]\nprecision = "base"\n')
    expected = ((later / 'relative-home') if relative else (root / 'first-home')) / '.libephemeris' / 'leb' / image.name
    from kerykeion.ephemeris_backend import backend
    owner = backend.ephe
    os.environ['HOME'] = str(root / 'other-home')
    os.chdir(later)
    # A late-created link still binds at first use, under the import-selected root.
    expected.parent.mkdir(parents=True)
    expected.symlink_to(image)
    inventory = owner.get_leb_inventory()
    assert inventory['ready'] and len(inventory['files']) == 1, inventory
    assert Path(inventory['files'][0]).absolute() == expected, inventory
    identity = owner.data_identity()
    position = owner.calc_ut(2451545., 0)
    owner.close()
    owner.reopen()
    assert owner.get_leb_inventory() == inventory
    assert owner.data_identity() == identity
    assert owner.calc_ut(2451545., 0) == position
    assert 'libephemeris' not in sys.modules
'''
        image = Path(os.environ["KERYKEION_LEB_FILE"]).resolve(strict=True)
        env = {key: value for key, value in os.environ.items()
               if not key.startswith(("KERYKEION_", "LIBEPHEMERIS_"))}
        env.update(KERYKEION_BACKEND="libephemeris", KERYKEION_LEB_MODE="leb")
        for mode in ("absolute", "relative"):
            with self.subTest(mode=mode):
                result = subprocess.run(
                    [sys.executable, "-I", "-B", "-c", code, mode, str(image)],
                    env=env, capture_output=True, text=True, timeout=20,
                )
                self.assertEqual(result.returncode, 0, result.stderr)

    def test_malformed_config_warns_during_import_and_retains_default_tier(self):
        code = r'''
import os
from pathlib import Path
import sys
import tempfile
import warnings

case = sys.argv[1]
with tempfile.TemporaryDirectory(prefix='kerykeion-config-warning-') as directory:
    root = Path(directory)
    os.chdir(root)
    os.environ['HOME'] = str(root)
    path = root / 'owned.toml'
    os.environ['LIBEPHEMERIS_CONFIG'] = str(path)
    os.environ['LIBEPHEMERIS_ENV_FILE'] = str(root / 'absent.env')
    path.write_text('[libephemeris\n' if case != 'valid' else '[libephemeris]\nprecision = 7\n')
    with warnings.catch_warnings(record=True) as records:
        warnings.simplefilter('error' if case == 'promoted' else 'always')
        try:
            from kerykeion.ephemeris_backend import backend
        except UserWarning as error:
            assert case == 'promoted'
            assert type(error) is UserWarning
        else:
            assert case != 'promoted'
            expected = [] if case == 'valid' else [UserWarning]
            assert [row.category for row in records] == expected
            assert backend.ephe.get_precision_tier() == 'medium'
            assert [row.category for row in records] == expected
    assert 'libephemeris' not in sys.modules
'''
        env = {key: value for key, value in os.environ.items()
               if not key.startswith(("KERYKEION_", "LIBEPHEMERIS_"))}
        env.update(KERYKEION_BACKEND="libephemeris", KERYKEION_LEB_MODE="horizons")
        for case in ("malformed", "valid", "promoted"):
            with self.subTest(case=case):
                result = subprocess.run(
                    [sys.executable, "-I", "-B", "-c", code, case],
                    env=env, capture_output=True, text=True, timeout=20,
                )
                self.assertEqual(result.returncode, 0, result.stderr)


class NativeCanonicalLebFileTests(unittest.TestCase):
    """Exercise automatic resource configuration through the installed facade."""

    def observe(self, code, case):
        image = Path(os.environ["KERYKEION_LEB_FILE"]).resolve(strict=True)
        env = {key: value for key, value in os.environ.items()
               if not key.startswith(("KERYKEION_", "LIBEPHEMERIS_"))}
        env.update(KERYKEION_BACKEND="libephemeris", KERYKEION_LEB_MODE="leb",
                   LIBEPHEMERIS_NETWORK_POLICY="sealed")
        result = subprocess.run(
            [sys.executable, "-I", "-B", "-c", CANONICAL_LEB_PROLOGUE + code, str(image), case],
            env=env, capture_output=True, text=True, timeout=30,
        )
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_automatic_canonical_leb_file_keeps_lazy_and_explicit_selection(self):
        for case in ("canonical", "environment", "explicit_file", "explicit_setup", "additive_file", "horizons"):
            with self.subTest(case=case):
                self.observe(r'''
from kerykeion.ephemeris_backend import backend
owner = backend.ephe
assert owner.selected_backend == "leb" and owner.current_config is None
assert "libephemeris" not in sys.modules
if case in {"canonical", "environment", "additive_file"}:
    # A valid import preceded a readable path. Bind the admitted bytes only now.
    selected.symlink_to(image)
elif case == "explicit_file":
    owner.select_leb(image)
    selected = image
elif case == "explicit_setup":
    owner.select_leb_setup(directory=image.parent, precision_tier="base", cumulative=False)
    selected = image
inventory = owner.get_leb_inventory()
if case == "horizons":
    assert inventory is None or (not inventory["ready"] and not inventory["files"]), inventory
    assert owner.get_calc_mode() == "horizons"
elif case == "explicit_setup":
    assert inventory["ready"] and len(inventory["files"]) == 4
    assert str(image) in inventory["files"]
else:
    assert inventory == dict(ready=True, error=None, files=[str(selected)], body_count=14), inventory
    assert owner.data_identity()["data_path"] == str(selected)
assert "libephemeris" not in sys.modules
''', case)

    def test_missing_and_corrupt_configured_leb_images_refuse(self):
        for case in ("canonical", "environment", "additive_file", "corrupt",
                     "magic", "version", "compression"):
            with self.subTest(case=case):
                self.observe(r'''
import struct
from kerykeion import _native
from kerykeion.ephemeris_backend import backend
owner = backend.ephe
if case == "corrupt":
    selected.write_bytes(b"bad")
elif case in {"magic", "version", "compression"}:
    header = bytearray(64)
    struct.pack_into("<4sI", header, 0, b"BAD!" if case == "magic" else b"LEB2",
                     9 if case == "version" else 2)
    selected.write_bytes(header)
operations = [lambda: owner.calc_ut(2451545., 0)]
if case != "additive_file":
    operations.insert(0, owner.get_leb_inventory)
    operations.append(lambda: owner.calc(2451545., 0))
for _ in range(2):
    for operation in operations:
        try:
            operation()
        except Exception as error:
            if case != "additive_file":
                assert type(error) is backend.DataNotFoundError, type(error)
                continue
            assert type(error) is _native.NativeCalculationError, type(error)
        else:
            raise AssertionError("an unavailable configured image must refuse")
assert owner.selected_backend == "leb" and owner.current_config is None and not owner.is_closed
assert "libephemeris" not in sys.modules
''', case)

    def test_reopen_reacquires_the_selected_leb_image(self):
        self.observe(r'''
from kerykeion.ephemeris_backend import backend
owner = backend.ephe
try:
    owner.get_leb_inventory()
except backend.DataNotFoundError as error:
    assert type(error) is backend.DataNotFoundError
else:
    raise AssertionError("the first inventory must report the missing file")
selected.symlink_to(image)
owner.select_leb(selected)
expected = owner.calc_ut(2451545., 0)
identity = owner.data_identity()
owner.close()
selected.unlink()
try:
    owner.reopen()
except Exception as error:
    from kerykeion import _native
    assert type(error) is _native.NativeCalculationError, type(error)
else:
    raise AssertionError("reopen must reacquire the selected image")
assert owner.is_closed
selected.symlink_to(image)
owner.reopen()
assert owner.data_identity() == identity
assert owner.calc_ut(2451545., 0) == expected
''', "canonical")


CANONICAL_LEB_PROLOGUE = r"""
import json
import os
from pathlib import Path
import sys
import tempfile

image, case = Path(sys.argv[1]), sys.argv[2]
root = Path(tempfile.mkdtemp(prefix="kerykeion-canonical-leb-"))
import atexit
import shutil
atexit.register(shutil.rmtree, root)
os.chdir(root)
os.environ["HOME"] = str(root)
os.environ["LIBEPHEMERIS_ENV_FILE"] = str(root / "absent.env")
selected = root / image.name
config = root / "canonical.toml"
config_path = root / "unused.leb2" if case in {"environment", "additive_file"} else selected
config.write_text("[libephemeris]\nleb_file = " + json.dumps(str(config_path)) + "\n")
os.environ["LIBEPHEMERIS_CONFIG"] = str(config)
if case == "environment":
    os.environ["LIBEPHEMERIS_LEB"] = str(selected)
elif case == "additive_file":
    os.environ["KERYKEION_LEB_FILE"] = str(selected)
    os.environ["LIBEPHEMERIS_LEB"] = str(root / "unused-env.leb2")
elif case == "horizons":
    os.environ["KERYKEION_LEB_MODE"] = "horizons"
"""


class NativeCanonicalTomlSchemaTests(unittest.TestCase):
    """Canonical import validates declarations without selecting new services."""

    def test_canonical_toml_types_keep_public_selection_and_lazy_inventory(self):
        code = r"""
import json
import logging
import os
from pathlib import Path
import sys
import tempfile

case = sys.argv[1]
expected = {
    'precision': ' base ', 'mode': 'unused-mode',
    'ephemeris': 'unused-main.bsp', 'leb_file': 'unused.leb2',
    'data_dir': './unused-data', 'log_level': ' info ',
    'auto_spk': True, 'spk_dir': './unused-spks',
    'strict_precision': False, 'network_policy': 'unused-policy',
    'iers_auto_download': False, 'iers_delta_t': True,
    'deltat_model': 'unused-model', 'mmap_preload': True,
    'mmap_preload_start': True, 'mmap_preload_end': 1234,
}
strings = {name for name, value in expected.items() if type(value) is str}
booleans = {'auto_spk', 'strict_precision', 'iers_auto_download', 'iers_delta_t', 'mmap_preload'}
values = dict(expected)
if case == 'wrong_types':
    values = {name: False if name in strings else 'not-bool' if name in booleans else 1.5 for name in expected}
else:
    assert case == 'complete'
with tempfile.TemporaryDirectory(prefix='kerykeion-canonical-schema-') as directory:
    root = Path(directory)
    os.chdir(root)
    for name in tuple(os.environ):
        if name.startswith('LIBEPHEMERIS_'):
            os.environ.pop(name)
    os.environ.pop('KERYKEION_LEB_FILE', None)
    os.environ.pop('KERYKEION_LEB_CONFIG', None)
    os.environ['HOME'] = str(root)
    os.environ['LIBEPHEMERIS_ENV_FILE'] = str(root / 'absent.env')
    config = root / 'config.toml'
    text = '[libephemeris]\n' + ''.join(name + ' = ' + json.dumps(values[name]) + '\n' for name in reversed(values))
    config.write_text(text + 'unknown_key = "ignored"\n', encoding='utf8')
    os.environ['LIBEPHEMERIS_CONFIG'] = str(config)
    from kerykeion.ephemeris_backend import backend
    owner = backend.ephe
    assert owner.current_config is None
    assert owner.get_calc_mode() == 'horizons'
    assert owner.get_network_policy() == 'allow'
    assert owner.get_precision_tier() == ('base' if case == 'complete' else 'medium')
    assert logging.getLogger('libephemeris').level == (logging.INFO if case == 'complete' else logging.WARNING)
    inventory = owner.get_leb_inventory()
    assert not inventory['ready'] and inventory['files'] == []
    assert owner.data_identity()['data_path'] is None
    assert not (root / 'unused-data').exists() and not (root / 'unused-spks').exists()
    assert 'libephemeris' not in sys.modules
"""
        env = dict(os.environ)
        env.update(KERYKEION_BACKEND="libephemeris", KERYKEION_LEB_MODE="horizons")
        for case in ("complete", "wrong_types"):
            with self.subTest(case=case):
                result = subprocess.run([sys.executable, "-I", "-B", "-c", code, case], env=env, capture_output=True, text=True, timeout=30)
                self.assertEqual(result.returncode, 0, result.stderr)

if __name__ == "__main__":
    unittest.main()
