"""Pinned raw-node factory models compared only in subprocess memory."""

import importlib.abc
import json
import math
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
from kerykeion import PlanetaryNodesFactory
from kerykeion.schemas.models import AstrologicalSubjectModel  # noqa: E402
from kerykeion.ephemeris_backend import backend  # noqa: E402

ORACLE_PYTHON = os.environ.get('KERYKEION_ORACLE_PYTHON', '')
ORACLE_SOURCE = os.environ.get('KERYKEION_ORACLE_SOURCE', '')
DATA = Path(os.environ.get("KERYKEION_LEB_FILE", Path.home() / ".libephemeris/leb/base_core.leb2"))
CASES = [(2451545.0, 'mean', ['Moon', 'Mars'], None),
         (2460111.0208333335, 'osculating', ['Mars'], None),
         (2451545.0, 'mean', ['Moon', 'Mars'], 'LAHIRI'),
         (2460111.0208333335, 'mean', ['Mars'], 'USER')]
DRIVER = """
import hashlib,json,sys
from pathlib import Path
source=Path(sys.argv[1]).resolve()
for file,digest in [('ephemeris_backend/backend.py','cf0526dccde5d382f764ac73dec0e12a3af4aca13c4b52d7fb14abd20e39f4e2'),
                    ('planetary_nodes/factory.py','65d4c25c5808c36620085b9f2c890ea84fef96ab754919466d4ed4708b461f2f')]:
    assert hashlib.sha256((source/'kerykeion'/file).read_bytes()).hexdigest()==digest
sys.path.insert(0,str(source))
from kerykeion import PlanetaryNodesFactory
from kerykeion.schemas.models import AstrologicalSubjectModel
from kerykeion.ephemeris_backend.backend import BACKEND_NAME
import libephemeris
assert BACKEND_NAME=='libephemeris' and libephemeris.__version__=='3.2.1'
libephemeris.set_precision_tier('base')
results=[]
for jd,method,planets,mode in json.loads(sys.argv[2]):
    extra={'custom_ayanamsa_t0':2451545.0,'custom_ayanamsa_ayan_t0':24.7} if mode=='USER' else {}
    subject=AstrologicalSubjectModel.model_construct(julian_day=jd,iso_formatted_utc_datetime='',zodiac_type='Sidereal' if mode else 'Tropical',sidereal_mode=mode,**extra)
    result=PlanetaryNodesFactory.from_subject(subject,method,planets)
    results.append(result.model_dump(mode='json'))
print(json.dumps(results))
"""


@unittest.skipUnless(ORACLE_PYTHON and Path(ORACLE_PYTHON).is_file()
                    and ORACLE_SOURCE and Path(ORACLE_SOURCE).is_dir() and DATA.is_file(),
                    'requires immutable source oracle and existing Base core')
class OraclePlanetaryNodesRawTests(unittest.TestCase):
    def tearDown(self):
        backend.ephe.select_analytical()

    def test_complete_models_source_order_and_zodiac_at_strict_budget(self):
        env = {key: value for key, value in os.environ.items() if not key.startswith('KERYKEION_')}
        env.update(PYTHONDONTWRITEBYTECODE='1', LIBEPHEMERIS_PRECISION='base')
        proc = subprocess.run([ORACLE_PYTHON, '-B', '-c', DRIVER, ORACLE_SOURCE, json.dumps(CASES)],
                              env=env, cwd='/tmp', capture_output=True, text=True, timeout=120)
        self.assertEqual(proc.returncode, 0, 'pinned raw-node factory oracle execution failed')
        references = json.loads(proc.stdout)
        self.assertEqual(len(references), len(CASES))
        backend.ephe.select_leb(str(DATA))
        mismatches = []
        numbers = 0
        maximum = 0.0

        def compare(actual, expected, path):
            nonlocal numbers, maximum
            if type(actual) is not type(expected):
                mismatches.append(path)
            elif isinstance(expected, dict):
                if actual.keys() != expected.keys(): mismatches.append(path)
                for key in actual.keys() & expected.keys(): compare(actual[key], expected[key], (*path, key))
            elif isinstance(expected, list):
                if len(actual) != len(expected): mismatches.append(path)
                for index, (left, right) in enumerate(zip(actual, expected)):
                    compare(left, right, (*path, index))
            elif isinstance(expected, float):
                numbers += 1
                delta = abs(actual - expected)
                maximum = max(maximum, delta)
                if not math.isfinite(delta) or delta > 1e-9: mismatches.append(path)
            elif actual != expected:
                mismatches.append(path)

        for index, ((jd, method, planets, mode), expected) in enumerate(zip(CASES, references)):
            extra = {'custom_ayanamsa_t0': 2451545.0, 'custom_ayanamsa_ayan_t0': 24.7} if mode == 'USER' else {}
            subject = AstrologicalSubjectModel.model_construct(julian_day=jd, iso_formatted_utc_datetime='',
                        zodiac_type='Sidereal' if mode else 'Tropical', sidereal_mode=mode, **extra)
            actual = PlanetaryNodesFactory.from_subject(subject, method, planets)
            compare(actual.model_dump(mode='json'), expected, (index,))
        print(f'raw-node factory source: cases={len(CASES)} numeric_fields={numbers} '
              f'mismatches={len(mismatches)} maximum_delta={maximum:.6e}')
        self.assertEqual(mismatches, [], 'full factory source contract differs at field paths')


if __name__ == '__main__':
    unittest.main()
