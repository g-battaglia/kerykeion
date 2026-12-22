"""Raw-house path/environment lifecycle snapshots; values stay in RAM only.

Seven scenarios, four frame/site variants and P/I systems preserve the original
264-input installed control. Public tuples and float64 bits are encoded without
coercion. Only the parent companion may serialize scalar comparison predicates;
a private snapshot worker must have an anonymous pipe, never a saved stream.
The original Swiss SE_EPHE_PATH mechanism remains unchanged. The separately
labeled Lib stream admits the SDK4 native data map and its own path policy;
missing-path outcomes remain visible and full-data scenarios must serve values.
"""
from __future__ import annotations

import hashlib
import importlib.metadata
import json
import os
from pathlib import Path
import stat
import struct
import sys

from compatibility_paths import real_backend

SCENARIOS = (
    'absolute-change', 'environment-removed', 'environment-empty',
    'absolute-to-relative', 'relative-to-absolute', 'close-reinstall',
    'intervening-explicit-setter',
)
VARIANTS = ('default', 'sidereal', 'observer', 'sidereal-observer')
SYSTEMS = ('P', 'I')
DATA_FILES = {'sepl_18.se1': 484061, 'semo_18.se1': 1304771}
BASE_STAGES = ('installed', 'environment-changed-without-setter',
               'same-requested-path-setter', 'after-reinstall-repeat')


def require(condition, message):
    if not condition:
        raise ValueError(message)


def sha(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def require_anonymous_pipe(stream):
    """Reject a snapshot worker pointed at a file, terminal or named FIFO."""
    try:
        info = os.fstat(stream.fileno())
    except (AttributeError, OSError, ValueError):
        raise ValueError('raw-house worker requires an anonymous output pipe') from None
    require(stat.S_ISFIFO(info.st_mode) and info.st_nlink == 0,
            'raw-house worker requires an anonymous output pipe')


def encode(value):
    """Preserve the exact public tuple type and float64 representation in RAM."""
    if type(value) is tuple:
        return ['tuple', [encode(item) for item in value]]
    if type(value) is float:
        return ['float64', struct.pack('>d', value).hex()]
    raise TypeError('unexpected public raw-house result type')


def valid_encoding(value):
    if type(value) is not list or len(value) != 2:
        return False
    tag, content = value
    if tag == 'tuple':
        return type(content) is list and all(valid_encoding(item) for item in content)
    return (tag == 'float64' and type(content) is str and len(content) == 16 and
            all(character in '0123456789abcdef' for character in content))


def expected_labels(backend="swisseph"):
    """Enumerate every original input/stage and every independently checked invariant."""
    backend = real_backend(backend)
    rows, checks = set(), set()
    for scenario in SCENARIOS:
        for variant in VARIANTS:
            prefix = scenario + '/' + variant
            stages = list(BASE_STAGES)
            checks.update(prefix + '/' + name for name in (
                'environment-alone-keeps-installed-path',
                'setter-transition-is-observable' if backend == 'swisseph' else 'same-native-path-reinstall-is-stable',
                'reinstalled-path-is-stable'))
            if scenario in ('absolute-to-relative', 'relative-to-absolute'):
                stages.append('cwd-changed-without-setter')
                checks.add(prefix + '/cwd-same-old-data-keeps-result')
            if scenario == 'close-reinstall':
                stages.extend(('native-close-without-setter', 'native-close-old-environment-control'))
                checks.add(prefix + '/native-close-ignores-environment-change')
            if scenario == 'intervening-explicit-setter':
                stages.append('environment-changed-after-second-install')
                checks.add(prefix + '/latest-global-install-is-retained')
            for stage in stages:
                for system in SYSTEMS:
                    label = prefix + '/' + stage + '/' + system
                    rows.add(label)
                    checks.add(label + ('/returns-public-value' if backend == 'swisseph'
                                        else '/returns-public-native-outcome'))
    if backend == 'libephemeris':
        rows = {'libephemeris/' + label for label in rows}
        checks = {'libephemeris/' + label for label in checks}
    return rows, checks


def lib_data_files(data, manifest, tier):
    """Admit the primary's frozen filename/size map, never infer expected sizes.

    The SDK inventory's historical missing-Extended entries remain history.
    Actual required existing files come from a separate pre-qualification map;
    publisher hashes neither replace this map nor block compatible local data.
    """
    require(manifest is not None, 'Lib raw-house data admission is required')
    metadata = json.loads(Path(manifest).read_text())
    require(metadata.get('sdk_revision') == 'bb630a91d0e425b5b23620fcdc2e6aa9f11a7687' and
            metadata.get('hash_differences_are_not_a_gate') is True and
            metadata.get('numerical_reference_values_stored') is False,
            'Lib raw-house data admission scope differs')
    tiers = ('base', 'medium', 'extended')
    require(tier in tiers, 'Lib raw-house precision tier is absent')
    groups = ('core', 'asteroids', 'exotics', 'apogee')
    expected = {f'{level}_{group}.leb2' for level in tiers for group in groups}
    rows = metadata.get('files', [])
    require(type(rows) is list and len(rows) == len(expected) and
            {row.get('name') for row in rows} == expected,
            'Lib raw-house data filename set differs')
    sizes = {}
    for row in rows:
        size = row.get('size_bytes')
        require(type(size) is int and size > 0, 'Lib raw-house declared byte size is invalid')
        path = data / 'leb' / row['name']
        require(path.resolve(strict=True) == Path(row['path']).resolve(strict=True) and
                path.is_file() and path.stat().st_size == size,
                'Lib raw-house data filename/origin/size admission failed')
        sizes[row['name']] = size
    return {f'leb/{level}_{group}.leb2': sizes[f'{level}_{group}.leb2']
            for level in tiers[:tiers.index(tier) + 1] for group in groups}


def admit_data(data, *, backend="swisseph", manifest=None, tier=None):
    """Admit exactly the two needed Swiss files by filename and byte size."""
    backend = real_backend(backend)
    data = Path(data).resolve(strict=True)
    files = DATA_FILES if backend == 'swisseph' else lib_data_files(data, manifest, tier)
    for name, size in files.items():
        path = data / name
        require(path.is_file() and path.stat().st_size == size, 'raw-house data filename/size admission failed')
    return data


def fixtures(root, data, *, backend="swisseph", manifest=None, tier=None):
    """Create only external empty directories and read-only admitted-data links."""
    data = admit_data(data, backend=backend, manifest=manifest, tier=tier)
    for name in ('full', 'empty', 'cwd-a', 'cwd-b'):
        (root / name).mkdir()
    for cwd in ('cwd-a', 'cwd-b'):
        (root / cwd / 'relative-full').mkdir()
        (root / cwd / 'relative-empty').mkdir()
    files = DATA_FILES if backend == 'swisseph' else lib_data_files(data, manifest, tier)
    for name in files:
        for folder in (root / 'full', root / 'cwd-a/relative-full', root / 'cwd-b/relative-full'):
            (folder / name).parent.mkdir(parents=True, exist_ok=True)
            (folder / name).symlink_to(data / name)


def admit_modules(package, ephe, native, *, runtime, pydantic_version,
                  source_root=None, source_image_sha256=None, native_sha256=None,
                  backend="swisseph"):
    """Require the selected runtime, actual backend version and admitted image."""
    backend = real_backend(backend)
    require(tuple(sys.version_info[:3]) == tuple(runtime), 'raw-house runtime admission differs')
    require(importlib.metadata.version('pydantic') == pydantic_version,
            'raw-house Pydantic admission differs')
    origin = Path(package.__file__).resolve(strict=True)
    if source_root is not None:
        require(origin == Path(source_root).resolve(strict=True) / 'kerykeion/__init__.py',
                'raw-house Source package origin differs')
        if backend == 'swisseph':
            require(ephe.version == '2.10.03' and source_image_sha256 and sha(ephe.__file__) == source_image_sha256,
                    'raw-house Source backend identity differs')
        else:
            distribution = importlib.metadata.distribution('libephemeris')
            images = [Path(distribution.locate_file(path)).resolve(strict=True)
                      for path in distribution.files if path.name.startswith('_core.') and path.name.endswith('.so')]
            require(ephe.__version__ == '4.0.0' and len(images) == 1 and
                    images[0].is_relative_to(Path(sys.prefix).resolve(strict=True)) and
                    source_image_sha256 and sha(images[0]) == source_image_sha256,
                    'raw-house Source SDK4 backend identity differs')
    else:
        prefix = Path(sys.prefix).resolve(strict=True)
        require(origin == prefix / 'python/kerykeion/__init__.py' and native is not None and
                Path(native.__file__).resolve(strict=True) == prefix / 'python/kerykeion/_native.abi3.so' and
                (native.native_swiss_version() == '2.10.03' if backend == 'swisseph'
                 else ephe.__version__ == '4.0.0' and ephe.selected_backend == 'leb') and
                native_sha256 and sha(native.__file__) == native_sha256,
                'raw-house installed native identity differs')


def snapshot(fixture, *, ephe_dir, runtime, pydantic_version, source_root=None,
             source_image_sha256=None, native_sha256=None, data_manifest=None):
    """Run the unchanged lifecycle recipe with explicit admitted external inputs.

    Runtime/Source/native checks precede calls. Only public reset/configuration
    operations execute; the full returned values and self-control operands never
    reach a file. Native close is compared with another reset state, preserving
    the original distinction from the setter's initialized state.
    """
    import kerykeion
    from kerykeion.ephemeris_backend import backend
    native = None
    if source_root is None:
        import kerykeion._native as native
    ephe = backend.ephe
    engine = real_backend()
    tier = os.environ.get('LIBEPHEMERIS_PRECISION')
    admit_modules(kerykeion, ephe, native, runtime=runtime, pydantic_version=pydantic_version,
                  source_root=source_root, source_image_sha256=source_image_sha256,
                  native_sha256=native_sha256, backend=engine)
    data = admit_data(ephe_dir, backend=engine, manifest=data_manifest, tier=tier)
    fixture = Path(fixture).resolve(strict=True)
    for folder in ('full', 'cwd-a/relative-full', 'cwd-b/relative-full'):
        files = DATA_FILES if engine == 'swisseph' else lib_data_files(data, data_manifest, tier)
        for name in files:
            require((fixture / folder / name).resolve(strict=True) == (data / name).resolve(strict=True),
                    'raw-house fixture data origin differs')
    root = Path(fixture).resolve()
    full, empty = root / 'full', root / 'empty'
    cwd_a, cwd_b = root / 'cwd-a', root / 'cwd-b'
    rows, checks = {}, {}

    def environment(value):
        if value is None:
            os.environ.pop('SE_EPHE_PATH', None)
        else:
            os.environ['SE_EPHE_PATH'] = str(value)

    def configure(variant):
        if 'sidereal' in variant:
            ephe.set_sid_mode(1, 0.0, 0.0)
        if 'observer' in variant:
            ephe.set_topo(12.5, 41.9, 100.0)

    def capture(prefix, stage, flags):
        result = {}
        for system in (b'P', b'I'):
            label = prefix + '/' + stage + '/' + system.decode('ascii')
            try:
                value = ephe.houses_ex2(2379000.5, 41.9, 12.5, system, flags)
                encoded = {'ok': True, 'value': encode(value)}
            except Exception as error:
                encoded = {'ok': False, 'error': [type(error).__name__, str(error)]}
            rows[label] = encoded
            result[system] = encoded
            if engine == 'swisseph':
                checks[label + '/returns-public-value'] = encoded['ok']
            else:
                # Missing explicit native paths retain their real public errors.
                # The two full-path scenarios must still serve actual geometry.
                # Every complete outcome is compared exactly by the controller.
                checks[label + '/returns-public-native-outcome'] = encoded['ok'] or (
                    not full_required and type(encoded.get('error')) is list and
                    len(encoded['error']) == 2 and all(type(word) is str and word for word in encoded['error']))
        return result

    def same(left, right):
        if engine == 'libephemeris':
            return all(left[key] == right[key] for key in left)
        return all(left[key]['ok'] and right[key]['ok'] and left[key] == right[key]
                   for key in left)

    def changed(left, right):
        return all(item['ok'] for item in left.values()) and all(
            item['ok'] for item in right.values()) and any(
                left[key] != right[key] for key in left)

    with backend.EPHEMERIS_LOCK:
        for scenario in SCENARIOS:
            for variant in VARIANTS:
                prefix = scenario + '/' + variant
                if engine == 'libephemeris':
                    prefix = 'libephemeris/' + prefix
                full_required = scenario in ('environment-removed', 'environment-empty')
                os.chdir(cwd_a)
                backend.reset_ephemeris_session()
                requested = full if scenario in ('environment-removed', 'environment-empty') else empty
                initial_env = empty if scenario in ('environment-removed', 'environment-empty') else full
                if scenario == 'relative-to-absolute':
                    initial_env = 'relative-full'
                environment(initial_env)
                ephe.set_ephe_path(str(requested))
                configure(variant)
                flags = 65536 if 'sidereal' in variant else 0
                before = capture(prefix, 'installed', flags)
                new_env = empty
                if scenario == 'environment-removed':
                    new_env = None
                elif scenario == 'environment-empty':
                    new_env = ''
                elif scenario == 'absolute-to-relative':
                    new_env = 'relative-empty'
                environment(new_env)
                repeated = capture(prefix, 'environment-changed-without-setter', flags)
                checks[prefix + '/environment-alone-keeps-installed-path'] = same(before, repeated)

                if scenario in ('absolute-to-relative', 'relative-to-absolute'):
                    os.chdir(cwd_b)
                    moved = capture(prefix, 'cwd-changed-without-setter', flags)
                    checks[prefix + '/cwd-same-old-data-keeps-result'] = same(before, moved)
                if scenario == 'close-reinstall':
                    # This is Source's documented cleanup, which falls back to
                    # native close without closing the public facade handle.
                    backend.reset_ephemeris_session()
                    configure(variant)
                    closed = capture(prefix, 'native-close-without-setter', flags)
                    # Native close can change tidal initialization relative to
                    # the setter's J2000 lunar read. Compare two reset states,
                    # not a reset state against that earlier initialized state.
                    environment(initial_env)
                    backend.reset_ephemeris_session()
                    configure(variant)
                    closed_control = capture(prefix, 'native-close-old-environment-control', flags)
                    checks[prefix + '/native-close-ignores-environment-change'] = same(closed, closed_control)
                    environment(new_env)

                ephe.set_ephe_path(str(requested))
                configure(variant)
                installed = capture(prefix, 'same-requested-path-setter', flags)
                if engine == 'swisseph':
                    checks[prefix + '/setter-transition-is-observable'] = changed(before, installed)
                else:
                    checks[prefix + '/same-native-path-reinstall-is-stable'] = same(before, installed)
                stable = capture(prefix, 'after-reinstall-repeat', flags)
                checks[prefix + '/reinstalled-path-is-stable'] = same(installed, stable)

                if scenario == 'intervening-explicit-setter':
                    environment(full)
                    newest = capture(prefix, 'environment-changed-after-second-install', flags)
                    checks[prefix + '/latest-global-install-is-retained'] = same(installed, newest)
                backend.reset_ephemeris_session()
    return {'admitted': True, 'rows': rows, 'checks': checks}
