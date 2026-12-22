"""Actual Source Swiss star surface, with native convenience controls in RAM."""
import importlib
import json
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from compatibility_paths import EPHE_DIR, NATIVE_LIB_VERSION, real_backend, select_real_backend

from installed_charts_support import differential

DATA = EPHE_DIR
DAY = 2460310.5


def snapshot():
    backend = importlib.import_module('kerykeion.ephemeris_backend.backend')
    ephe = backend.ephe
    ephe.set_ephe_path(DATA)
    results = {}
    for object_index, name in enumerate(('Sirius', 'Spica')):
        for flags in (2, 258, 65538):
            ephe.set_sid_mode(1)
            results[str(object_index) + '/' + str(flags)] = ephe.fixstar2_ut(name, DAY, flags)
        results['magnitude/' + str(object_index)] = ephe.fixstar2_mag(name)
    ephe.close()
    return results


class PublicRawStarBoundaryDifferential(unittest.TestCase):
    def test_actual_swiss_star_outputs_match_reference(self):
        differential(self, Path(__file__))

    def test_public_convenience_uses_the_existing_complete_star_service(self):
        from kerykeion.ephemeris_backend import backend
        ephe = backend.ephe
        ephe.select_swiss()
        ephe.set_ephe_path(DATA)
        try:
            value = ephe.star(DAY, 'Sirius')
            self.assertEqual(list(value), ['name', 'longitude', 'latitude', 'speed',
                'declination', 'magnitude', 'source', 'precision_class', 'source_is_requested'])
            raw = ephe.fixstar2_ut('Sirius', DAY, 258)
            equatorial = ephe.fixstar2_ut('Sirius', DAY, 258 | 2048)
            self.assertTrue(value['name'] == raw[1], 'native star name differs')
            for field, slot in [('longitude', 0), ('latitude', 1), ('speed', 3)]:
                self.assertTrue(value[field] == raw[0][slot], field + ' differs from native service')
                self.assertIs(type(value[field]), float)
            self.assertTrue(value['declination'] == equatorial[0][1], 'native declination differs')
            self.assertTrue(value['magnitude'] == ephe.fixstar2_mag('Sirius')[0], 'native magnitude differs')
            self.assertIs(type(value['source']), str)
            self.assertIs(type(value['precision_class']), str)
            self.assertIs(type(value['source_is_requested']), bool)
            value['name'] = 'mutated public result'
            self.assertTrue(ephe.star(DAY, 'Sirius')['name'] == raw[1], 'result mutation leaked')
            with backend.ephemeris_session(ephe_path=DATA, zodiac_type='Sidereal', sidereal_mode='LAHIRI'):
                inherited = ephe.star(DAY, 'Spica')
                explicit = ephe.star(DAY, 'Spica', zodiac_type='Sidereal', sidereal_mode='LAHIRI')
                self.assertTrue(inherited == explicit, 'active star frame differs')
            for names in ([], ['Sirius'], iter(['Spica'])):
                with self.assertRaises(AttributeError) as caught:
                    ephe.batch_fixstars_ut(names, DAY)
                self.assertEqual(str(caught.exception),
                    'The analytical selection exposes no batch_fixstars_ut extension.')
            with self.assertRaises(ValueError) as caught:
                ephe.star(DAY, ' ')
            self.assertEqual(str(caught.exception), 'catalog_name must be a non-empty fixed-star name')
            version = ephe.__version__
            self.assertIs(type(version), str)
            self.assertTrue(version)
            ephe.close()
            self.assertEqual(ephe.__version__, version)
            with self.assertRaises(backend.EpheSessionClosedError):
                ephe.star(DAY, 'Sirius')
        finally:
            ephe.select_swiss()
            ephe.set_ephe_path(DATA)


def lib_snapshot(root):
    """Compare current SDK4 raw and batch words on the same ordinary inputs."""
    from installed_differential import admit_lib_snapshot

    backend = importlib.import_module('kerykeion.ephemeris_backend.backend')
    admit_lib_snapshot(backend, root)
    ephe = backend.ephe
    ephe.set_ephe_path(DATA)
    results = {}
    for object_index, name in enumerate(('Sirius', 'Spica')):
        for flags in (2, 258, 65538):
            ephe.set_sid_mode(1)
            results[str(object_index) + '/' + str(flags)] = ephe.fixstar2_ut(name, DAY, flags)
        results['magnitude/' + str(object_index)] = ephe.fixstar2_mag(name)
    ephe.set_sid_mode(0)
    for index, names in enumerate(([], ['Sirius'], iter(['Spica']))):
        try:
            value = ephe.batch_fixstars_ut(names, DAY)
        except TypeError as error:
            assert index == 2 and str(error), 'declared sequence input failed'
            results['batch/' + str(index)] = ['invalid-entry', 'TypeError', True]
        else:
            assert index != 2, 'iterator accepted as the declared Sequence[str]'
            results['batch/' + str(index)] = value
    results['batch/tuple'] = ephe.batch_fixstars_ut(('Spica',), DAY)
    results['batch/missing-slots'] = ephe.batch_fixstars_ut(
        ['Sirius', 'missing-s1-star', 'Spica'], DAY, 258, skip_errors=True)
    ephe.close()
    return results


class LibPublicRawStarBoundaryDifferential(unittest.TestCase):
    def test_actual_lib_star_and_batch_outputs_match_reference(self):
        differential(self, Path(__file__), snapshot="--snapshot-lib")

    def test_public_convenience_uses_the_existing_complete_star_service(self):
        from kerykeion.ephemeris_backend import backend
        ephe = backend.ephe
        select_real_backend(ephe)
        ephe.set_ephe_path(DATA)
        try:
            value = ephe.star(DAY, 'Sirius')
            self.assertEqual(list(value), ['name', 'longitude', 'latitude', 'speed',
                'declination', 'magnitude', 'source', 'precision_class', 'source_is_requested'])
            raw = ephe.fixstar2_ut('Sirius', DAY, 258)
            equatorial = ephe.fixstar2_ut('Sirius', DAY, 258 | 2048)
            self.assertTrue(value['name'] == raw[1], 'native star name differs')
            for field, slot in [('longitude', 0), ('latitude', 1), ('speed', 3)]:
                self.assertTrue(value[field] == raw[0][slot], field + ' differs from native service')
                self.assertIs(type(value[field]), float)
            self.assertTrue(value['declination'] == equatorial[0][1], 'native declination differs')
            self.assertTrue(value['magnitude'] == ephe.fixstar2_mag('Sirius')[0], 'native magnitude differs')
            self.assertIs(type(value['source']), str)
            self.assertIs(type(value['precision_class']), str)
            self.assertIs(type(value['source_is_requested']), bool)
            value['name'] = 'mutated public result'
            self.assertTrue(ephe.star(DAY, 'Sirius')['name'] == raw[1], 'result mutation leaked')
            with backend.ephemeris_session(ephe_path=DATA, zodiac_type='Sidereal', sidereal_mode='LAHIRI'):
                inherited = ephe.star(DAY, 'Spica')
                explicit = ephe.star(DAY, 'Spica', zodiac_type='Sidereal', sidereal_mode='LAHIRI')
                self.assertTrue(inherited == explicit, 'active star frame differs')
            for names, count in (([], 0), (['Sirius'], 1), (('Spica',), 1)):
                batch = ephe.batch_fixstars_ut(names, DAY)
                self.assertIs(type(batch), tuple)
                self.assertEqual(len(batch), count)
                self.assertTrue(all(type(place) is tuple and len(place) == 3 for place in batch))
            # The SDK declares Sequence[str]; a list iterator is retained as an
            # invalid entry, whose third-party conversion wording is outside the typed compatibility contract.
            with self.assertRaises(TypeError) as caught:
                ephe.batch_fixstars_ut(iter(['Spica']), DAY)
            self.assertTrue(str(caught.exception))
            missing = ephe.batch_fixstars_ut(
                ['Sirius', 'missing-s1-star', 'Spica'], DAY, 258, skip_errors=True)
            self.assertEqual(len(missing), 3)
            self.assertIsNone(missing[1])
            with self.assertRaises(ValueError) as caught:
                ephe.star(DAY, ' ')
            self.assertEqual(str(caught.exception), 'catalog_name must be a non-empty fixed-star name')
            version = ephe.__version__
            self.assertEqual(version, NATIVE_LIB_VERSION)
            ephe.close()
            self.assertEqual(ephe.__version__, version)
            with self.assertRaises(backend.EpheSessionClosedError):
                ephe.star(DAY, 'Sirius')
        finally:
            select_real_backend(ephe)
            ephe.set_ephe_path(DATA)


if __name__ == '__main__':
    if '--snapshot-lib' in sys.argv:
        sys.path.insert(0, sys.argv[-1])
        print(json.dumps(lib_snapshot(Path(sys.argv[-1])), ensure_ascii=True))
    elif '--snapshot' in sys.argv:
        sys.path.insert(0, sys.argv[-1])
        print(json.dumps(snapshot(), ensure_ascii=True))
    else:
        selected = ("LibPublicRawStarBoundaryDifferential" if real_backend() == "libephemeris"
                    else "PublicRawStarBoundaryDifferential")
        unittest.main(defaultTest=selected)
