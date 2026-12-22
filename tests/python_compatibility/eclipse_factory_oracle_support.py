"""Compare public eclipse models on the same native LibEphemeris SDK."""

import json
import math
import os
from pathlib import Path
import subprocess

import utc_sdk_support as sdk

MODELS = '''
def factory_models(factory, locality, field):
    values = []
    for zodiac, mode in [('Tropical', None), ('Sidereal', 'LAHIRI')]:
        kwargs = dict(start_year=2024, count=1, zodiac_type=zodiac, sidereal_mode=mode)
        result = (factory.search_global(**kwargs) if locality == 'global'
                  else factory.search_from_location(41.9, 12.5, **kwargs))
        values.append([item.model_dump(mode='json') for item in getattr(result, field)])
    return values
'''
DRIVER = sdk.DRIVER + MODELS + '''
from site import addsitedir
if sys.argv[8]:
    addsitedir(sys.argv[8])
source = Path(sys.argv[1])
assert hashlib.sha256((source/'kerykeion/eclipses/factory.py').read_bytes()).hexdigest() == 'ed8a7ea14cbd4bc7f2bff9c80ac538ff5604fa65b24e30516460de41dbc05fe7'
sys.path.insert(0, str(source))
from kerykeion import EclipseFactory
ephe.set_calc_mode('leb')
ephe.set_network_policy('sealed')
ephe.set_precision_tier('base')
ephe.set_leb_file(sys.argv[5])
print(json.dumps(factory_models(EclipseFactory, sys.argv[6], sys.argv[7])))
'''
_context = {}
exec(MODELS, _context)
factory_models = _context['factory_models']


def compare_factory(test, locality, field):
    from kerykeion import EclipseFactory

    image = os.environ.get('KERYKEION_LEB_FILE', str(sdk.DATA))
    assert Path(image).is_file()
    env = {key: value for key, value in os.environ.items() if not key.startswith('KERYKEION_')}
    env['KERYKEION_BACKEND'] = 'libephemeris'
    run = subprocess.run(
        [sdk.LIB_PYTHON, '-I', '-B', '-c', DRIVER, sdk.SOURCE, '[]',
         'libephemeris', sdk.SDK_DIGEST, image, locality, field,
         os.environ.get('KERYKEION_TEST_FACTORY_REFERENCE_DEPENDENCIES', '')],
        cwd='/tmp', env=env, capture_output=True, text=True, timeout=240,
    )
    test.assertEqual(run.returncode, 0, run.stderr)
    expected = json.loads(run.stdout)
    sdk.backend.ephe.select_leb(image)
    test.addCleanup(sdk.backend.ephe.reopen)
    actual = factory_models(EclipseFactory, locality, field)
    counts = {'models': sum(map(len, expected)), 'float_words': 0}

    def compare(value, reference, path):
        test.assertIs(type(value), type(reference), path)
        if isinstance(reference, dict):
            test.assertEqual(value.keys(), reference.keys(), path)
            for key, item in reference.items():
                compare(value[key], item, f'{path}.{key}')
        elif isinstance(reference, list):
            test.assertEqual(len(value), len(reference), path)
            for index, (left, right) in enumerate(zip(value, reference, strict=True)):
                compare(left, right, f'{path}[{index}]')
        elif isinstance(reference, float):
            counts['float_words'] += 1
            test.assertTrue(math.isfinite(value) and math.isfinite(reference), path)
            test.assertLessEqual(abs(value-reference), 1e-9, path)
        else:
            test.assertEqual(value, reference, path)

    test.assertEqual(counts['models'], 2)
    compare(actual, expected, 'models')
    print(f'{locality} {field} {counts}')
