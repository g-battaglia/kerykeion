"""Finite source session masks and validation; no astronomical reference data."""

import importlib.abc
import json
import os
from pathlib import Path
import subprocess
import sys
import unittest


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition('.')[0] in {'libephemeris', 'swisseph', 'skyfield'}:
            raise AssertionError(f'forbidden Python engine import: {fullname}')
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion.ephemeris_backend import backend  # noqa: E402

ORACLE_PYTHON = os.environ.get('KERYKEION_ORACLE_PYTHON', '')
ORACLE_SOURCE = os.environ.get('KERYKEION_ORACLE_SOURCE', '')
SOURCE_SHA = 'cf0526dccde5d382f764ac73dec0e12a3af4aca13c4b52d7fb14abd20e39f4e2'
PERSPECTIVES = ('Apparent Geocentric', 'True Geocentric', 'Heliocentric',
                'Barycentric', 'Topocentric', 'Selenocentric', 'Mercurycentric',
                'Venuscentric', 'Marscentric', 'Jupitercentric', 'Saturncentric')
CASES = [{}]
for perspective in PERSPECTIVES:
    for zodiac in ('Tropical', 'Sidereal'):
        kwargs = dict(perspective_type=perspective, zodiac_type=zodiac)
        if zodiac == 'Sidereal': kwargs['sidereal_mode'] = 'LAHIRI'
        if perspective == 'Topocentric': kwargs['topo'] = (12.5, 41.9, 100.0)
        CASES.append(kwargs)
CASES += [dict(zodiac_type='Sidereal', sidereal_mode='USER',
               custom_ayanamsa_t0=2451545.0, custom_ayanamsa_ayan_t0=24.0),
          dict(zodiac_type='Sidereal', sidereal_mode='USER',
               custom_ayanamsa_t0=2451545.0, custom_ayanamsa_ayan_t0=24.0,
               perspective_type='Topocentric', topo=(-180, 90, 0)),
          dict(ephe_path='/data/explicit-missing')]
CASES += [dict(zodiac_type='invalid'), dict(perspective_type='invalid'),
          dict(perspective_type='Topocentric'),
          dict(perspective_type='Topocentric', topo=(0, 91, 0)),
          dict(perspective_type='Topocentric', topo=(-181, 0, 0)),
          dict(perspective_type='Topocentric', topo=(0, 0)),
          dict(zodiac_type='Sidereal', sidereal_mode='USER')]
DRIVER = """
import hashlib,json,sys
from pathlib import Path
source=Path(sys.argv[1]).resolve()
assert hashlib.sha256((source/'kerykeion/ephemeris_backend/backend.py').read_bytes()).hexdigest()==sys.argv[2]
sys.path.insert(0,str(source))
from kerykeion.ephemeris_backend.backend import ephemeris_session,BACKEND_NAME
import libephemeris
assert BACKEND_NAME=='libephemeris' and libephemeris.__version__=='3.2.1'
result=[]
for kwargs in json.loads(sys.argv[3]):
    try:
        with ephemeris_session(**kwargs) as flags: result.append(['value',type(flags).__name__,flags])
    except Exception as error: result.append(['error',type(error).__name__,str(error)])
print(json.dumps(result))
"""


@unittest.skipUnless(
    ORACLE_PYTHON and Path(ORACLE_PYTHON).is_file()
    and ORACLE_SOURCE and (Path(ORACLE_SOURCE) / 'kerykeion/ephemeris_backend/backend.py').is_file(),
    'requires immutable source oracle',
)
class OracleSessionFlagsTests(unittest.TestCase):
    def test_source_type_masks_and_validation(self):
        env = {key: value for key, value in os.environ.items() if not key.startswith('KERYKEION_')}
        env['PYTHONDONTWRITEBYTECODE'] = '1'
        proc = subprocess.run(
            [ORACLE_PYTHON, '-B', '-c', DRIVER, ORACLE_SOURCE, SOURCE_SHA, json.dumps(CASES)],
            cwd='/tmp', env=env, capture_output=True, text=True, timeout=60,
        )
        self.assertEqual(proc.returncode, 0, 'session source oracle execution failed')
        expected = json.loads(proc.stdout)
        self.assertEqual(len(expected), len(CASES))
        backend.ephe.select_analytical()
        masks = errors = 0
        for index, (kwargs, reference) in enumerate(zip(CASES, expected)):
            try:
                with backend.ephemeris_session(**kwargs) as flags:
                    actual = ['value', type(flags).__name__, flags]
                    masks += 1
            except Exception as error:
                actual = ['error', type(error).__name__, str(error)]
                errors += 1
            self.assertEqual(actual, reference, f'source session mismatch at input {index}')
            self.assertIsNone(backend.ephe.current_config)
        print(f'session source: cases={len(CASES)} masks={masks} errors={errors} exact')


if __name__ == '__main__':
    unittest.main()
