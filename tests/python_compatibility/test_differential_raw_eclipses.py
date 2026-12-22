"""Raw eclipse public buffers against Source on the same native Swiss data.

Results are compared in child-process memory, never stored as reference vectors.
The assertions report only scalar pass/fail. Existing searches and their
physical tolerances are not changed by this transport migration.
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
    result = {}

    def observe(label, invoke):
        value = invoke()
        result[label] = {
            'value': [value[0], [[struct.pack('>d', word).hex() for word in part]
                                for part in value[1:]]],
            'tuple': isinstance(value, tuple),
            'types': [type(part).__name__ for part in value],
            'lengths': [len(part) for part in value if isinstance(part, tuple)],
            'nested_float_types': [all(type(word) is float for word in part)
                                   for part in value if isinstance(part, tuple)],
        }
        return value

    seed = 2460310.5
    site = (12.5, 41.9, 0.0)
    solar = observe('solar/global', lambda: ephe.sol_eclipse_when_glob(seed))
    lunar = observe('lunar/global', lambda: ephe.lun_eclipse_when(seed))
    observe('solar/global/keyword', lambda: ephe.sol_eclipse_when_glob(tjdut=seed, flags=2, ecltype=0, backwards=False))
    observe('lunar/global/keyword', lambda: ephe.lun_eclipse_when(tjdut=seed, flags=2, ecltype=0, backwards=False))
    for backward in (1, -1):
        observe('solar/global/backward/' + str(backward), lambda: ephe.sol_eclipse_when_glob(seed, 2, 0, backward))
        observe('lunar/global/backward/' + str(backward), lambda: ephe.lun_eclipse_when(seed, 2, 0, backward))
    observe('solar/where', lambda: ephe.sol_eclipse_where(solar[1][0]))
    observe('solar/where/keyword', lambda: ephe.sol_eclipse_where(tjdut=solar[1][0], flags=2))
    observe('solar/how', lambda: ephe.sol_eclipse_how(solar[1][0], site))
    observe('solar/how/list', lambda: ephe.sol_eclipse_how(tjdut=solar[1][0], geopos=list(site), flags=2))
    observe('lunar/how', lambda: ephe.lun_eclipse_how(lunar[1][0], site))
    observe('lunar/how/list', lambda: ephe.lun_eclipse_how(tjdut=lunar[1][0], geopos=list(site), flags=2))
    observe('solar/local', lambda: ephe.sol_eclipse_when_loc(seed, site))
    observe('lunar/local', lambda: ephe.lun_eclipse_when_loc(seed, site))
    observe('solar/local/backward', lambda: ephe.sol_eclipse_when_loc(tjdut=seed, geopos=list(site), flags=2, backwards=True))
    observe('lunar/local/backward', lambda: ephe.lun_eclipse_when_loc(tjdut=seed, geopos=list(site), flags=2, backwards=True))

    # Raw flags continue to select their own frame. Chart-session defaults must
    # not replace these explicit raw request bits or the explicit observer.
    with backend.ephemeris_session(ephe_path=data, zodiac_type='Sidereal',
                                   sidereal_mode='LAHIRI',
                                   perspective_type='Topocentric',
                                   topo=(0.0, 45.0, 100.0)):
        observe('solar/global/in-session', lambda: ephe.sol_eclipse_when_glob(seed, 2))
        observe('lunar/global/in-session', lambda: ephe.lun_eclipse_when(seed, 2))
        observe('solar/how/in-session', lambda: ephe.sol_eclipse_how(solar[1][0], site, 2))
        observe('lunar/how/in-session', lambda: ephe.lun_eclipse_how(lunar[1][0], site, 2))
    return result


class PublicRawEclipsesDifferential(unittest.TestCase):
    def test_native_swiss_raw_buffers_match_reference(self):
        differential(self, Path(__file__))


if __name__ == '__main__':
    if '--snapshot' in sys.argv:
        sys.path.insert(0, sys.argv[-1])
        print(json.dumps(snapshot(), ensure_ascii=True))
    else:
        unittest.main()
