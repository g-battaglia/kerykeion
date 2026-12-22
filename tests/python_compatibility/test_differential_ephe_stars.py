"""Six public Swiss fixed-star entries against the pinned Source in RAM.

These raw facade calls use identical real Swiss catalog/data configuration.
Only inputs and pass/fail outcomes may be retained; no reference vectors are
written. Custom ephe application controls remain in the fixed-star group.
"""

from __future__ import annotations

import contextlib
import io
import json
import os
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from compatibility_paths import real_backend, SOURCE_PYTHON, SOURCE_REPOSITORY, SOURCE_ROOT

ROOT = Path(__file__).resolve().parents[2]
POSITIONS = ('fixstar_ut', 'fixstar2_ut', 'fixstar', 'fixstar2')
MAGNITUDES = ('fixstar_mag', 'fixstar2_mag')


def snapshot():
    from kerykeion.ephemeris_backend import backend
    ephe = backend.ephe
    path = os.environ.get('KERYKEION_EPHE_PATH', str(Path.home() / '.kerykeion/sweph'))
    assert (Path(path) / 'sefstars.txt').stat().st_size == 136_618
    ephe.set_ephe_path(path)
    ephe.set_sid_mode(ephe.SIDM_FAGAN_BRADLEY, 0.0, 0.0)
    ephe.set_topo(0.0, 0.0, 0.0)
    result = {}

    def read(case, name, *args, **kwargs):
        try:
            value = getattr(ephe, name)(*args, **kwargs)
        except Exception as error:
            # The raw backend owns lookup diagnostics. The typed compatibility contract preserves
            # Kerykeion-raised errors, not pyswisseph's exception name or C
            # diagnostic formatting. Both backends must expose their declared
            # Error with a useful diagnostic; application handlers are covered
            # independently by the synthetic-provider differential group.
            assert isinstance(error, ephe.Error)
            assert str(error)
            result[case] = ['error', 'backend lookup error']
            return
        assert type(value) is tuple
        if name in POSITIONS:
            assert len(value) == 3 and type(value[0]) is tuple
            assert len(value[0]) == 6 and all(type(word) is float for word in value[0])
            assert type(value[1]) is str and type(value[2]) is int
        else:
            assert len(value) == 2 and type(value[0]) is float and type(value[1]) is str
        result[case] = ['ok', value]

    for name in POSITIONS:
        for star in ('Spica', 'Sirius', ',alVir', '1'):
            read(name + '/default/' + star, name, star, 2451545.0)
        for flags in (0, 2, 258, 2 | 2048, 2 | 4096, 2 | 8192):
            read(name + '/flags/' + str(flags), name, 'Spica', 2451545.0, flags)
        for star in ('', 'not-a-real-native-star', 'Siri', 'Sirius%'):
            read(name + '/lookup/' + star, name, star, 2451545.0)
        read(name + '/past', name, 'Spica', 1700000.5, 2)
    for name in POSITIONS:
        assert result[name + '/default/Spica'][0] == 'ok'
    for name in MAGNITUDES:
        for star in ('Spica', 'Sirius', ',alVir', '1', '', 'not-a-real-native-star', 'Siri', 'Sirius%'):
            read(name + '/' + star, name, star)

    for name in MAGNITUDES:
        assert result[name + '/Spica'][0] == 'ok'

    try:
        # Keep the previously reported ancient-date boundary in the installed
        # matrix. The full native tuple is compared in RAM on both runtimes.
        for mode in (ephe.SIDM_FAGAN_BRADLEY, ephe.SIDM_LAHIRI,
                     ephe.SIDM_RAMAN, ephe.SIDM_USER):
            ephe.set_sid_mode(mode, 2451545.0 if mode == ephe.SIDM_USER else 0.0,
                             24.2 if mode == ephe.SIDM_USER else 0.0)
            for flags in (2 | 65536, 258 | 65536):
                read('fixstar_ut/bce/' + str(mode) + '/' + str(flags),
                     'fixstar_ut', 'Spica', 1700000.5, flags)
        ephe.set_sid_mode(ephe.SIDM_LAHIRI, 0.0, 0.0)
        ephe.set_topo(12.5, 41.9, 100.0)
        for name in POSITIONS:
            for flags in (2 | 65536, 258 | 32768, 258 | 65536 | 32768):
                read(name + '/configured/' + str(flags), name, 'Sirius', 2451545.0, flags)
        # The existing USER implementation owns the epoch/offset convention;
        # the facade must transport these configured values without decoding.
        ephe.set_sid_mode(ephe.SIDM_USER, 2451545.0, 24.2)
        for name in POSITIONS:
            read(name + '/user', name, 'Spica', 2451545.0, 2 | 65536)
        for name in MAGNITUDES:
            read(name + '/configured', name, 'Spica')
    finally:
        ephe.set_sid_mode(ephe.SIDM_FAGAN_BRADLEY, 0.0, 0.0)
        ephe.set_topo(0.0, 0.0, 0.0)

    with backend.ephemeris_session(zodiac_type='Sidereal', sidereal_mode='LAHIRI',
                                   perspective_type='Topocentric', topo=(10.0, 44.0, 20.0)):
        for name in POSITIONS:
            read(name + '/session-explicit', name, 'Spica', 2451545.0, 258 | 65536 | 32768)
            read(name + '/session-default', name, 'Spica', 2451545.0)
    return result


class PublicSwissStars(unittest.TestCase):
    def test_six_raw_star_entries_match_source(self):
        sys.path.insert(0, str(ROOT))
        from tools.rust_core.differential import run_children
        source_python = SOURCE_PYTHON
        outputs = run_children({
            'source': [str(source_python), '-B', str(Path(__file__).resolve()), '--snapshot', str(SOURCE_ROOT)],
            'candidate': [sys.executable, '-B', str(Path(__file__).resolve()), '--snapshot'],
        }, dict(os.environ, KERYKEION_BACKEND=real_backend()), parallel=False)
        source, candidate = [json.loads(outputs[name]) for name in ('source', 'candidate')]
        self.assertEqual(set(source), set(candidate))
        for case in source:
            with self.subTest(case=case):
                self.assertTrue(source[case] == candidate[case], 'native star tuple/flags/name/error differs')


def lib_snapshot(source):
    from kerykeion.ephemeris_backend import backend
    ephe = backend.ephe
    path = os.environ.get('KERYKEION_EPHE_PATH', str(Path.home() / '.kerykeion/sweph'))
    from test_differential_fixed_stars import lib_catalog_admission
    lib_catalog_admission(source)
    ephe.set_ephe_path(path)
    ephe.set_sid_mode(ephe.SIDM_FAGAN_BRADLEY, 0.0, 0.0)
    ephe.set_topo(0.0, 0.0, 0.0)
    result = {}

    def read(case, name, *args, **kwargs):
        try:
            value = getattr(ephe, name)(*args, **kwargs)
        except Exception as error:
            # Both sides select the same native SDK, so retain its complete
            # public lookup diagnostic as well as the successful native words.
            assert isinstance(error, ephe.Error)
            assert str(error)
            result[case] = ['error', type(error).__name__, str(error)]
            return
        assert type(value) is tuple
        if name in POSITIONS:
            assert len(value) == 3 and type(value[0]) is tuple
            assert len(value[0]) == 6 and all(type(word) is float for word in value[0])
            assert type(value[1]) is str and type(value[2]) is int
        else:
            assert len(value) == 2 and type(value[0]) is float and type(value[1]) is str
        result[case] = ['ok', value]

    for name in POSITIONS:
        for star in ('Spica', 'Sirius', ',alVir', '1'):
            read(name + '/default/' + star, name, star, 2451545.0)
        for flags in (0, 2, 258, 2 | 2048, 2 | 4096, 2 | 8192):
            read(name + '/flags/' + str(flags), name, 'Spica', 2451545.0, flags)
        for star in ('', 'not-a-real-native-star', 'Siri', 'Sirius%'):
            read(name + '/lookup/' + star, name, star, 2451545.0)
        read(name + '/past', name, 'Spica', 1700000.5, 2)
    for name in POSITIONS:
        assert result[name + '/default/Spica'][0] == 'ok'
    for name in MAGNITUDES:
        for star in ('Spica', 'Sirius', ',alVir', '1', '', 'not-a-real-native-star', 'Siri', 'Sirius%'):
            read(name + '/' + star, name, star)

    for name in MAGNITUDES:
        assert result[name + '/Spica'][0] == 'ok'

    try:
        # Keep the previously reported ancient-date boundary in the installed
        # matrix. The full native tuple is compared in RAM on both runtimes.
        for mode in (ephe.SIDM_FAGAN_BRADLEY, ephe.SIDM_LAHIRI,
                     ephe.SIDM_RAMAN, ephe.SIDM_USER):
            ephe.set_sid_mode(mode, 2451545.0 if mode == ephe.SIDM_USER else 0.0,
                             24.2 if mode == ephe.SIDM_USER else 0.0)
            for flags in (2 | 65536, 258 | 65536):
                read('fixstar_ut/bce/' + str(mode) + '/' + str(flags),
                     'fixstar_ut', 'Spica', 1700000.5, flags)
        ephe.set_sid_mode(ephe.SIDM_LAHIRI, 0.0, 0.0)
        ephe.set_topo(12.5, 41.9, 100.0)
        for name in POSITIONS:
            for flags in (2 | 65536, 258 | 32768, 258 | 65536 | 32768):
                read(name + '/configured/' + str(flags), name, 'Sirius', 2451545.0, flags)
        # The existing USER implementation owns the epoch/offset convention;
        # the facade must transport these configured values without decoding.
        ephe.set_sid_mode(ephe.SIDM_USER, 2451545.0, 24.2)
        for name in POSITIONS:
            read(name + '/user', name, 'Spica', 2451545.0, 2 | 65536)
        for name in MAGNITUDES:
            read(name + '/configured', name, 'Spica')
    finally:
        ephe.set_sid_mode(ephe.SIDM_FAGAN_BRADLEY, 0.0, 0.0)
        ephe.set_topo(0.0, 0.0, 0.0)

    with backend.ephemeris_session(zodiac_type='Sidereal', sidereal_mode='LAHIRI',
                                   perspective_type='Topocentric', topo=(10.0, 44.0, 20.0)):
        for name in POSITIONS:
            read(name + '/session-explicit', name, 'Spica', 2451545.0, 258 | 65536 | 32768)
            read(name + '/session-default', name, 'Spica', 2451545.0)
    return result


class PublicLibStars(unittest.TestCase):
    def test_six_raw_star_entries_match_source(self):
        sys.path.insert(0, str(ROOT))
        from tools.rust_core.differential import run_children
        outputs = run_children({
            'source': [str(SOURCE_PYTHON), '-B', str(Path(__file__).resolve()), '--snapshot-lib', str(SOURCE_ROOT)],
            'candidate': [sys.executable, '-B', str(Path(__file__).resolve()), '--snapshot-lib'],
        }, dict(os.environ, KERYKEION_BACKEND=real_backend()), parallel=False)
        source, candidate = [json.loads(outputs[name]) for name in ('source', 'candidate')]
        self.assertEqual(set(source), set(candidate))
        for case in source:
            with self.subTest(case=case):
                self.assertTrue(source[case] == candidate[case], 'native Lib star tuple/flags/name/error differs')


if __name__ == '__main__':
    if len(sys.argv) > 1 and sys.argv[1] in ('--snapshot', '--snapshot-lib'):
        sys.path.insert(0, str(ROOT))
        from tools.rust_core.differential import verify_source
        source = Path(sys.argv[2]) if len(sys.argv) > 2 else None
        if source is not None:
            verify_source(source, SOURCE_REPOSITORY)
            sys.path.insert(0, str(source))
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            import kerykeion
            if len(sys.argv) == 2:
                from installed_differential import snapshot_package_root
                candidate_root = snapshot_package_root(ROOT)
                assert Path(kerykeion.__file__).resolve().is_relative_to(candidate_root)
            value = lib_snapshot(source) if sys.argv[1] == '--snapshot-lib' else snapshot()
        if source is not None:
            verify_source(source, SOURCE_REPOSITORY)
        print(json.dumps(value, ensure_ascii=False))
    else:
        selected = "PublicLibStars" if real_backend() == "libephemeris" else "PublicSwissStars"
        unittest.main(defaultTest=selected)
