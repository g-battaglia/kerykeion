"""Original scalar solar maximum cases against the admitted SDK."""
import json
import os
import struct
import subprocess
import unittest
import warnings

import utc_sdk_support as sdk


backend = sdk.backend
SEED=2460409.28
EPOCHS=[2451545.,2460310.5,SEED]
SITES=[(None,None),(41.9,12.5),(32.7767,-96.797)]
CASES=[(jd,lat,lon,0.,radius,2) for jd in EPOCHS for lat,lon in SITES for radius in (.125,.5,0.,-.125)]
CASES += [(SEED,lat,lon,0.,.125,flags) for lat,lon in (SITES[0],SITES[2])
          for flags in (None,0,4,258,65538,'ignored',{})]
CASES += [(jd,32.7767,-96.797,1250.,.125,2) for jd in EPOCHS]
CASES += [(None,None,None,0.,.125,2),('date',None,None,0.,.125,2),
          (SEED,None,None,0.,None,2),(SEED,None,None,0.,'range',2),
          (SEED,32.7,None,0.,.125,2),(SEED,None,-96.8,0.,.125,2),
          (SEED,'north',-96.8,0.,.125,2),(SEED,32.7,'east',0.,.125,2),
          (SEED,32.7,-96.8,'height',.125,2),(SEED,32.7,-96.8,'__nan_height__',.125,2)]

OBSERVE = '''
def observe(owner, case, sdk_call):
    args = list(case)
    if args[3] == '__nan_height__':
        args[3] = float('nan')
    if sdk_call:
        # The consumer deliberately accepts any object in the inert flags slot.
        args = args[:5]
    with warnings.catch_warnings(record=True) as emitted:
        warnings.simplefilter('always')
        getter = getattr(owner, 'sol_eclipse_max_time', None)
        out = {'available': getter is not None}
        if getter is not None:
            try:
                value = getter(*args)
            except Exception as error:
                out = {'error': qualified_exception_class(type(error))}
            else:
                assert type(value) is tuple and len(value) == 2
                assert all(type(word) is float for word in value)
                out['words'] = [struct.pack('>d', word).hex() for word in value]
    out['warnings'] = [[w.category.__name__, str(w.message)] for w in emitted]
    return out
'''
DRIVER = sdk.DRIVER + "import struct\n" + OBSERVE + '''
is_lib = sys.argv[3] == 'libephemeris'
if is_lib:
    ephe.set_calc_mode('leb')
    ephe.set_network_policy('sealed')
    ephe.set_precision_tier('base')
    ephe.set_leb_file(sys.argv[5])
print(json.dumps([observe(ephe, case, is_lib) for case in json.loads(sys.argv[2])]))
'''
_CONTEXT = {'struct': struct, 'warnings': warnings,
            'qualified_exception_class': sdk.qualified_exception_class}
exec(OBSERVE, _CONTEXT)
observe = _CONTEXT['observe']


class SolarMaximumMixin:
    def compare(self, python, engine):
        env = {key: value for key, value in os.environ.items() if not key.startswith('KERYKEION_')}
        env.update(KERYKEION_BACKEND=engine, PYTHONDONTWRITEBYTECODE='1')
        proc = subprocess.run(
            [python, '-I', '-B', '-c', DRIVER, sdk.SOURCE, json.dumps(CASES),
             engine, sdk.SDK_DIGEST, str(sdk.DATA)],
            cwd='/tmp', env=env, capture_output=True, text=True, timeout=180,
        )
        self.assertEqual(proc.returncode, 0, 'admitted solar maximum oracle failed')
        expected = json.loads(proc.stdout)
        is_lib = engine == 'libephemeris'
        if is_lib:
            backend.ephe.select_leb(sdk.DATA)
        self.addCleanup(backend.ephe.reopen)
        values = 0
        for index, (case, reference) in enumerate(zip(CASES, expected, strict=True)):
            with self.subTest(case=index):
                actual = observe(backend.ephe, case, False)
                if not is_lib:
                    self.assertEqual(reference, {'available': False, 'warnings': []})
                    self.assertEqual(actual, reference)
                elif index >= 53:
                    # A nonfinite local height reaches the solver. Its ValueError
                    # must now match the SDK, just like every other rejection.
                    if case[3] == '__nan_height__':
                        self.assertEqual(reference, {'error': 'builtins.ValueError', 'warnings': []})
                    self.assertIn('error', reference)
                    self.assertEqual(actual, reference)
                else:
                    self.assertTrue('words' in actual and actual == reference,
                                    'solar maximum binary64 result or warning differs')
                    values += 1
        self.assertEqual(values, 53 if is_lib else 0)
        print(f'{engine} solar maximum cases={len(CASES)} exact_pairs={values}')


@unittest.skipUnless(sdk.ENGINE == 'libephemeris' and sdk.LIB_PYTHON and sdk.SDK_DIGEST,
                     'requires the admitted LibEphemeris SDK')
class OracleSolarMaximumTests(SolarMaximumMixin, unittest.TestCase):
    def test_complete_global_local_and_error_protocol(self):
        self.compare(sdk.LIB_PYTHON, 'libephemeris')


@unittest.skipUnless(sdk.ENGINE == 'swisseph' and sdk.SOURCE and sdk.SWISS_PYTHON and sdk.SDK_DIGEST,
                     'requires the admitted Swiss source')
class OracleSwissSolarMaximumTests(SolarMaximumMixin, unittest.TestCase):
    def test_source_optional_absence(self):
        self.compare(sdk.SWISS_PYTHON, 'swisseph')


if __name__ == '__main__':
    unittest.main()
