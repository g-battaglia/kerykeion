"""Public visual-limiting-magnitude transport against Source Swiss in RAM."""
import importlib
import json
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from compatibility_paths import EPHE_DIR

from installed_charts_support import differential

DATA = EPHE_DIR
SITE = (12.5, 41.9, 0.0)
AIR = (1013.25, 15.0, 40.0, 0.0)
VIEWER = (36.0, 1.0, 0.0, 1.0, 10.0, 0.8)


def snapshot():
    backend = importlib.import_module('kerykeion.ephemeris_backend.backend')
    ephe = backend.ephe
    ephe.set_ephe_path(DATA)
    results = {}
    statuses = set()
    # Some source C wrappers lowercase their borrowed string argument in place.
    # Stable input indices keep that out-of-scope memory mutation out of the
    # fixture labels; every actual status and all ten numeric words still match.
    for object_index, name in enumerate(('Venus', 'Moon', 'Sirius')):
        for quarter in range(4):
            value = ephe.vis_limit_mag(2460310.5 + quarter / 4, SITE, AIR, VIEWER, name, 2)
            status, words = value
            assert type(value) is tuple and type(status) is float
            assert type(words) is tuple and len(words) == 10
            assert all(type(word) is float for word in words)
            statuses.add(status)
            results['object/' + str(object_index) + '/' + str(quarter)] = value
    assert -2.0 in statuses and any(status >= 0 for status in statuses)
    for flags in (4, 2 | 512, 2 | 4096, 2 | 8192):
        results['flags/' + str(flags)] = ephe.vis_limit_mag(
            tjdut=2460310.75, geopos=list(SITE), atmo=list(AIR),
            observer=list(VIEWER), objname='Venus', flags=flags)
    with backend.ephemeris_session(ephe_path=DATA, zodiac_type='Sidereal',
                                   sidereal_mode='LAHIRI',
                                   perspective_type='Topocentric',
                                   topo=(-70.0, -33.0, 1200.0)):
        results['configured'] = ephe.vis_limit_mag(
            2460310.75, SITE, AIR, VIEWER, 'Venus', 2)
    return results


class PublicRawVisibilityDifferential(unittest.TestCase):
    def test_native_swiss_complete_visibility_and_below_horizon_match_reference(self):
        differential(self, Path(__file__))

    def test_public_own_empty_and_sun_errors_use_valid_declared_inputs(self):
        from kerykeion.ephemeris_backend import backend
        for name, expected in [
            ('', 'objname cannot be empty'),
            ('Sun', 'it makes no sense to call vis_limit_mag() for the Sun'),
            ('15', 'illegal planet number 15.'),
        ]:
            with self.subTest(name=name), self.assertRaises(backend.Error) as caught:
                backend.ephe.vis_limit_mag(2460310.5, SITE, AIR, VIEWER, name, 2)
            prefix = 'vis_limit_mag: ' if backend.ephe.selected_backend == 'leb' else ''
            self.assertEqual(str(caught.exception), prefix + expected)


if __name__ == '__main__':
    if '--snapshot' in sys.argv:
        sys.path.insert(0, sys.argv[-1])
        print(json.dumps(snapshot(), ensure_ascii=True))
    else:
        unittest.main()
