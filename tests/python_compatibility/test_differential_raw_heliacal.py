"""Public raw heliacal results against Source Swiss, compared only in RAM."""
import importlib
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from compatibility_paths import real_backend, select_real_backend, EPHE_DIR

from installed_differential import differential
from test_differential_moon_phase_details import print_snapshot

DATA = EPHE_DIR
SEED = 2460310.5
SITE = (12.5, 41.9, 0.0)
AIR = (1013.25, 15.0, 40.0, 0.0)
VIEWER = (36.0, 1.0, 0.0, 1.0, 10.0, 0.8)


def snapshot():
    backend = importlib.import_module('kerykeion.ephemeris_backend.backend')
    ephe = backend.ephe
    ephe.set_ephe_path(DATA)
    results = {}

    def observe(label, operation):
        value = operation()
        results[label] = {'value': value, 'tuple': type(value) is tuple,
                          'length': len(value),
                          'float_words': all(type(word) is float for word in value)}

    for name, event in [('Venus', 1), ('Venus', 2), ('Mercury', 3),
                        ('Mercury', 4), ('Jupiter', 1), ('Sirius', 1)]:
        label = name + '/' + str(event)
        observe('visibility/' + label, lambda: ephe.heliacal_ut(
            SEED, SITE, AIR, VIEWER, name, event, 2))
    for name, event in [('Venus', 1), ('Moon', 3), ('Sun', 1), ('Sirius', 1)]:
        observe('phenomena/' + name, lambda: ephe.heliacal_pheno_ut(
            tjdut=SEED, geopos=list(SITE), atmo=list(AIR), observer=list(VIEWER),
            objname=name, eventtype=event, flags=2))
    for flags in (512, 1024):
        observe('visibility/control/' + str(flags), lambda: ephe.heliacal_ut(
            tjdut=SEED, geopos=SITE, atmo=AIR, observer=VIEWER,
            objname='Venus', eventtype=1, flags=flags))
    with backend.ephemeris_session(ephe_path=DATA, zodiac_type='Sidereal',
                                   sidereal_mode='LAHIRI',
                                   perspective_type='Topocentric',
                                   topo=(-70.0, -33.0, 1200.0)):
        observe('configured/visibility', lambda: ephe.heliacal_ut(
            SEED, SITE, AIR, VIEWER, 'Venus', 1, 2))
        observe('configured/phenomena', lambda: ephe.heliacal_pheno_ut(
            SEED, SITE, AIR, VIEWER, 'Venus', 1, 2))
    return results


class PublicRawHeliacalDifferential(unittest.TestCase):
    def test_native_swiss_visibility_and_complete_phenomena_match_reference(self):
        differential(self, Path(__file__))

    def test_public_convenience_uses_the_existing_default_service(self):
        from kerykeion.ephemeris_backend import backend
        from kerykeion import _native
        ephe = backend.ephe
        select_real_backend(ephe)
        ephe.set_ephe_path(DATA)
        atmosphere = (1013.25, 15.0, 40.0, 0.0)
        viewer = (36.0, 1.0, 0.0, 1.0, 10.0, 0.8)
        with backend.ephemeris_session(ephe_path=DATA):
            raw = ephe.heliacal_ut(SEED, SITE, atmosphere, viewer, 'Venus', 1, 2)
            value = ephe.heliacal(SEED, 'Venus', 1, SITE[1], SITE[0], SITE[2],
                                  atmosphere, viewer)
            self.assertIs(type(value), dict)
            self.assertTrue(value['julian_day'] == raw[0], 'same-service instant differs')
            self.assertEqual(value['event'], 'heliacal_rising')
            with self.assertRaises(_native.NativeCalculationError) as caught:
                ephe.heliacal(SEED, ' ', 1, SITE[1], SITE[0])
            self.assertEqual(caught.exception.args[0], 'invalid_configuration')


if __name__ == '__main__':
    if '--snapshot' in sys.argv:
        print_snapshot(snapshot)
    else:
        unittest.main()
