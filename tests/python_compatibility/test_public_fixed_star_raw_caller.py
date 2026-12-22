"""Installed raw discovery protocol with real catalog entries/native positions."""
import importlib.abc
import os
import subprocess
import sys
import unittest
from unittest.mock import patch


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition('.')[0] in {'libephemeris', 'swisseph', 'skyfield'}:
            raise AssertionError(f'forbidden Python engine import: {fullname}')
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion import AstrologicalSubjectFactory  # noqa: E402
from kerykeion.ephemeris_backend import backend  # noqa: E402
from kerykeion.fixed_stars.catalog import FixedStarCatalog  # noqa: E402
from kerykeion.fixed_stars.factory import FixedStarDiscoveryFactory  # noqa: E402

class RawDiscoveryTests(unittest.TestCase):
    def setUp(self):
        backend.ephe.select_leb(os.environ['KERYKEION_LEB_FILE'])
        self.subject = AstrologicalSubjectFactory.from_birth_data(
            name='Raw stars', year=2023, month=6, day=15, hour=14, minute=30,
            lng=12.5, lat=41.9, tz_str='Europe/Rome', online=False,
            active_points=['Sun'])
        entries = FixedStarCatalog.list_all()
        self.names = list(dict.fromkeys(entry.name for entry in entries))
        self.targets = ('Sirius', 'Regulus')
        self.assertTrue(set(self.targets) <= set(self.names))

    def tearDown(self):
        backend.reset_ephemeris_session()

    def test_raw_patch_controls_optional_failure_and_legacy_is_unused(self):
        def read(name, day, flags):
            if name == 'Sirius':
                raise RuntimeError('raw probe')
            return ((self.subject.sun.abs_pos + 180) % 360, 0., 1., 0., 0., 0.), name, flags

        with patch.object(backend.ephe, 'star', side_effect=AssertionError('legacy read')), \
             patch.object(backend.ephe, 'fixstar_ut', side_effect=read) as raw, \
             self.assertLogs('kerykeion.fixed_stars.factory', level='DEBUG') as logged:
            result = FixedStarDiscoveryFactory.find_prominent_stars(self.subject, orb=0)
        self.assertEqual([call.args[0] for call in raw.call_args_list], self.names)
        self.assertEqual(result, [])
        self.assertEqual([r.getMessage() for r in logged.records if r.levelname == 'DEBUG'],
                         ['Skipping star Sirius: raw probe'])

    def test_native_raw_pair_masks_order_identity_and_actual_trace(self):
        for mode in ({'zodiac_type': 'Tropical'},
                     {'zodiac_type': 'Sidereal', 'sidereal_mode': 'LAHIRI'},
                     {'zodiac_type': 'Sidereal', 'sidereal_mode': 'USER',
                      'custom_ayanamsa_t0': 2451545.0, 'custom_ayanamsa_ayan_t0': 23.5}):
            subject = self.subject.model_copy(update=mode)
            flags = backend.ephe.FLG_SWIEPH | backend.ephe.FLG_SPEED
            if mode['zodiac_type'] == 'Sidereal': flags |= backend.ephe.FLG_SIDEREAL
            equatorial = (flags & ~backend.ephe.FLG_SIDEREAL) | backend.ephe.FLG_EQUATORIAL
            def read(name, day, mask):
                return (self.subject.sun.abs_pos, 0., 1., 0., 0., 0.), name, mask

            with patch.object(backend.ephe, 'star', side_effect=AssertionError('legacy read')), \
                 patch.object(backend.ephe, 'fixstar_ut', side_effect=read) as raw:
                result = FixedStarDiscoveryFactory.find_prominent_stars(subject, orb=0)
            self.assertEqual([call.args for call in raw.call_args_list],
                             [(name, subject.julian_day, mask) for name in self.names
                              for mask in (flags, equatorial)])
            self.assertEqual(len(result), len(self.names))
            self.assertEqual(len({p.name for p in result}), len(self.names))
            self.assertTrue(all(p.source is None for p in result))
        native = FixedStarDiscoveryFactory.find_prominent_stars(self.subject, orb=180)
        sirius = next(point for point in native if point.name == 'Sirius')
        self.assertEqual((sirius.source, sirius.precision_class), ('LEB', 'ephemeris'))
        self.assertEqual(backend.ephe.get_trace_results(), {})

    def test_outside_orb_avoids_equatorial_read_and_restores_parent_trace(self):
        with backend.ephemeris_trace():
            backend.ephe.calc_ut(self.subject.julian_day, 0)
            parent = backend.ephe.get_trace_results()
            def read(name, day, flags):
                return ((self.subject.sun.abs_pos + 180) % 360, 0., 1., 0., 0., 0.), name, flags
            with patch.object(backend.ephe, 'fixstar_ut', side_effect=read) as raw:
                result = FixedStarDiscoveryFactory.find_prominent_stars(self.subject, orb=0)
            self.assertEqual(result, [])
            self.assertEqual(raw.call_count, len(self.names))
            self.assertTrue(all(not call.args[2] & backend.ephe.FLG_EQUATORIAL
                                for call in raw.call_args_list))
            self.assertEqual(backend.ephe.get_trace_results(), parent)
            backend.ephe.calc_ut(self.subject.julian_day, 1)
            self.assertEqual(set(backend.ephe.get_trace_results()), {0, 1})
        self.assertEqual(backend.ephe.get_trace_results(), {})

    def test_equatorial_failure_resets_scope_and_skips_only_failed_entry(self):
        def read(name, day, flags):
            if name == 'Sirius' and flags & backend.ephe.FLG_EQUATORIAL:
                raise RuntimeError('equatorial probe')
            longitude = self.subject.sun.abs_pos
            if name not in self.targets:
                longitude = (longitude + 180) % 360
            return (longitude, 0., 1., 0., 0., 0.), name, flags

        with backend.ephemeris_trace():
            backend.ephe.calc_ut(self.subject.julian_day, 0)
            parent = backend.ephe.get_trace_results()
            with patch.object(backend.ephe, 'fixstar_ut', side_effect=read) as raw, \
                 self.assertLogs('kerykeion.fixed_stars.factory', level='DEBUG') as logged:
                result = FixedStarDiscoveryFactory.find_prominent_stars(self.subject, orb=0)
            self.assertEqual(raw.call_count, len(self.names) + len(self.targets))
            self.assertEqual([p.name for p in result], ['Regulus'])
            self.assertEqual([r.getMessage() for r in logged.records if r.levelname == 'DEBUG'],
                             ['Skipping star Sirius: equatorial probe'])
            self.assertEqual(backend.ephe.get_trace_results(), parent)

    def test_absent_trace_leaves_provenance_unset(self):
        def read(name, day, flags):
            return (self.subject.sun.abs_pos, 0., 1., 0., 0., 0.), name, flags

        with patch.object(backend.ephe, 'fixstar_ut', side_effect=read), \
             patch.object(backend.ephe, 'start_tracing', side_effect=AttributeError('no channel')) as start:
            result = FixedStarDiscoveryFactory.find_prominent_stars(self.subject, orb=0)
        self.assertEqual(start.call_count, len(self.names))
        self.assertEqual(len(result), len(self.names))
        self.assertTrue(all(p.source is None and p.precision_class is None for p in result))
        backend.ephe.close()
        try:
            self.assertEqual(FixedStarDiscoveryFactory.find_prominent_stars(self.subject, orb=0), [])
            self.assertTrue(backend.ephe.is_closed)
        finally:
            backend.ephe.reopen()

    def test_snapshot_patch_is_per_star_and_unknown_source_is_not_promoted(self):
        labels = {'Sirius': 'LEB', 'Regulus': 'ASSIST'}
        snapshots = [{1: labels[name]} if name in labels else {} for name in self.names]
        with backend.ephemeris_trace():
            backend.ephe.calc_ut(self.subject.julian_day, 0)
            parent = backend.ephe.get_trace_results()
            with patch.object(backend.ephe, 'get_trace_results', side_effect=snapshots) as snapshot:
                result = FixedStarDiscoveryFactory.find_prominent_stars(self.subject, orb=180)
            self.assertEqual(snapshot.call_count, len(self.names))
            self.assertEqual(backend.ephe.get_trace_results(), parent)
        targets = {point.name: point for point in result if point.name in labels}
        self.assertEqual({name: (point.source, point.precision_class) for name, point in targets.items()},
                         {'Sirius': ('LEB', 'ephemeris'), 'Regulus': ('ASSIST', 'numerical-model')})
        self.assertTrue(all(point.ephemeris_coverage_start_jd is None and point.source_reviewed is None
                            for point in targets.values()))

    def test_swiss_partial_warning_once_and_empty_warning_repeats(self):
        if os.environ.get('KERYKEION_TEST_DISCOVERY_WARNING_CHILD') != '1':
            child = subprocess.run(
                [sys.executable, '-I', '-B', __file__,
                 'RawDiscoveryTests.test_swiss_partial_warning_once_and_empty_warning_repeats'],
                env=dict(os.environ, KERYKEION_TEST_DISCOVERY_WARNING_CHILD='1'),
                capture_output=True, text=True, timeout=30,
            )
            self.assertEqual(child.returncode, 0, child.stderr)
            return
        subject = self.subject.model_copy(update={'active_points': ['Sun']})

        def read(name, day, flags):
            if name == 'Regulus':
                raise RuntimeError('catalog probe')
            return (subject.sun.abs_pos, 0., 1., 0., 0., 0.), name, flags

        logger = 'kerykeion.fixed_stars.factory'
        if backend.BACKEND_NAME == 'swisseph':
            with patch.object(backend.ephe, 'fixstar_ut', side_effect=read):
                with self.assertLogs(logger, level='WARNING') as first:
                    result = FixedStarDiscoveryFactory.find_prominent_stars(subject, orb=0)
                self.assertEqual(len(first.records), 1)
                self.assertIn(f'1 of {len(self.names)}', first.records[0].getMessage())
                with self.assertNoLogs(logger, level='WARNING'):
                    FixedStarDiscoveryFactory.find_prominent_stars(subject, orb=0)
            with patch.object(backend.ephe, 'fixstar_ut', side_effect=RuntimeError('no catalog')):
                for _ in range(2):
                    with self.assertLogs(logger, level='WARNING') as empty:
                        self.assertEqual(FixedStarDiscoveryFactory.find_prominent_stars(subject, orb=0), [])
                    self.assertIn(f'{len(self.names)} of {len(self.names)}', empty.records[0].getMessage())
        else:
            with patch.object(backend.ephe, 'fixstar_ut', side_effect=read), \
                 self.assertNoLogs(logger, level='WARNING'):
                result = FixedStarDiscoveryFactory.find_prominent_stars(subject, orb=0)
        self.assertEqual(set(point.name for point in result), set(self.names) - {'Regulus'})
        self.assertTrue(all(point.source is None for point in result))


if __name__ == '__main__':
    unittest.main()
