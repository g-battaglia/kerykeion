"""Public raw occultation buffers on the same Source/candidate Swiss data.

Only scalar pass/fail leaves the test. Complete returned words stay in the two
child-process pipes and RAM; no astronomical reference vectors are stored.
"""
import importlib
import json
from pathlib import Path
import struct
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from compatibility_paths import EPHE_DIR

from installed_differential import differential


def snapshot():
    backend = importlib.import_module('kerykeion.ephemeris_backend.backend')
    ephe = backend.ephe
    data = EPHE_DIR
    ephe.set_ephe_path(data)
    results = {}

    def observe(label, operation):
        value = operation()
        results[label] = {
            'value': [value[0], [[struct.pack('>d', word).hex() for word in part]
                                for part in value[1:]]],
            'tuple': type(value) is tuple,
            'types': [type(part).__name__ for part in value],
            'lengths': [len(part) for part in value if isinstance(part, tuple)],
            'float_words': [all(type(word) is float for word in part)
                            for part in value if isinstance(part, tuple)],
        }
        return value

    seed = 2460310.5
    site = (12.5, 41.9, 0.0)
    for body in (3, 5, 'Regulus'):
        label = str(body)
        event = observe(label + '/global',
                        lambda: ephe.lun_occult_when_glob(seed, body))
        observe(label + '/where', lambda: ephe.lun_occult_where(event[1][0], body))
        for control in (32768, 32769):
            suffix = label + '/' + str(control)
            observe(suffix + '/global', lambda: ephe.lun_occult_when_glob(
                tjdut=seed, body=body, flags=2, ecltype=0, backwards=control))
            observe(suffix + '/local', lambda: ephe.lun_occult_when_loc(
                tjdut=seed, body=body, geopos=list(site), flags=2,
                backwards=control))
    # Explicit raw operands retain their meaning inside an active chart frame.
    with backend.ephemeris_session(ephe_path=data, zodiac_type='Sidereal',
                                   sidereal_mode='LAHIRI',
                                   perspective_type='Topocentric',
                                   topo=(-70.0, -33.0, 1200.0)):
        observe('configured/global', lambda: ephe.lun_occult_when_glob(
            seed, 3, 2, 0, 32768))
        observe('configured/local', lambda: ephe.lun_occult_when_loc(
            seed, 3, site, 2, 32768))
    return results


class PublicRawOccultationsDifferential(unittest.TestCase):
    def test_native_swiss_raw_contacts_and_geography_match_reference(self):
        differential(self, Path(__file__))


if __name__ == '__main__':
    if '--snapshot' in sys.argv:
        sys.path.insert(0, sys.argv[-1])
        print(json.dumps(snapshot(), ensure_ascii=True))
    else:
        unittest.main()
