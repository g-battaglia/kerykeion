"""Complete global solar invocation against the selected pinned SDK."""

import unittest

import json
import os
import struct
import subprocess
import warnings

from compatibility_paths import EPHE_DIR
from raw_eclipse_sdk_support import OBSERVE, compare_lib_exception
import utc_sdk_support as sdk

DAY = 2460310.5
CASES = [
    ([], {}), ([], {'bad': 0}), ([2451545.0], {'tjdut': 2451545.0}),
    ([2451545.0, 2, 0, False, 0], {}), ([2451545.0], {'bad': 0}),
    ([], {'flags': 2}), ([], {'tjdut': None, 'bad': 0}),
    ([None], {}), (['date'], {}),
    ([None], {'flags': None}), ([DAY], {'flags': None}),
    ([DAY], {'flags': 'flags'}), ([DAY], {'flags': 2.5}),
    ([DAY], {'ecltype': None}), ([DAY], {'ecltype': 'mask'}),
    ([DAY], {'ecltype': 2.5}),
    ([DAY], {'ecltype': 17}), ([DAY], {'ecltype': 34}),
    ([DAY], {'backwards': None}),
    ([DAY], {'backwards': []}),
    ([DAY], {'backwards': {'kind': 'callback'}}),
    ([{'kind': 'callback'}], {'bad': 0}),
    ([DAY], {'flags': {'kind': 'callback'}, 'bad': 0}),
    ([DAY], {'ecltype': {'kind': 'callback'}, 'bad': 0}),
    ([DAY], {'flags': 2**65}), ([DAY], {'flags': 2**31}),
    ([DAY], {'ecltype': 2**65}), ([DAY], {'ecltype': -2**31-1}),
    ([DAY], {'backwards': {'kind': 'exit'}}),
    ([], {'tjdut': DAY, 'flags': 2, 'ecltype': 0, 'backwards': False, 'bad': 0}),
    ([], {'tjdut': DAY}),
    ([], {'tjdut': DAY, 'flags': 2, 'ecltype': 4, 'backwards': False}),
    ([DAY], {'flags': 2, 'backwards': True}),
]


INVOCATION = '''
def invoke(owner, operation, args, kwargs):
    kind = 'lunar' if operation.startswith('lun_') else 'solar'

    def decode(value):
        if not isinstance(value, dict):
            return value

        class Operand:
            def fail(self, operation):
                error = (SystemExit(f'original {kind} exit') if value['kind'] == 'exit'
                         else RuntimeError(f'original {kind} {operation}'))
                error.add_note(f'original {kind} note')
                raise error

            def __float__(self): self.fail('real')
            def __index__(self): self.fail('index')
            def __and__(self, other): self.fail('bit')
            def __bool__(self): self.fail('bool')

        return Operand()

    with warnings.catch_warnings(record=True) as emitted:
        warnings.simplefilter('always')
        try:
            value = getattr(owner, operation)(*[decode(x) for x in args],
                                              **{k: decode(v) for k, v in kwargs.items()})
        except BaseException as error:
            result = {'error': qualified_exception_class(type(error))}
        else:
            assert type(value) is tuple and len(value) == 2 and len(value[1]) == 10
            result = {'value': words(value)}
    result['warnings'] = [[w.category.__name__, str(w.message)] for w in emitted]
    return result
'''
DRIVER = sdk.DRIVER + 'import struct\n' + OBSERVE + INVOCATION + '''
if sys.argv[3] == 'libephemeris':
    ephe.set_calc_mode('leb')
    ephe.set_network_policy('sealed')
    ephe.set_precision_tier('base')
    ephe.set_leb_file(sys.argv[5])
else:
    ephe.set_ephe_path(sys.argv[5])
print(json.dumps([invoke(ephe, sys.argv[6], args, kwargs) for args, kwargs in json.loads(sys.argv[2])]))
'''
_context = {'struct': struct, 'warnings': warnings,
            'qualified_exception_class': sdk.qualified_exception_class}
exec(OBSERVE + INVOCATION, _context)
invoke = _context['invoke']


class GlobalInvocationOracle:
    def compare_cases(self, engine):
        owner = sdk.backend.ephe
        lib = engine == 'libephemeris'
        resource = os.environ.get('KERYKEION_LEB_FILE', str(sdk.DATA)) if lib else EPHE_DIR
        self.addCleanup(owner.reopen)
        if lib:
            owner.select_leb(resource)
        else:
            owner.select_swiss()
            owner.set_ephe_path(resource)
        env = {key: value for key, value in os.environ.items() if not key.startswith('KERYKEION_')}
        env['KERYKEION_BACKEND'] = engine
        run = subprocess.run(
            [sdk.LIB_PYTHON if lib else sdk.SWISS_PYTHON, '-I', '-B', '-c', DRIVER, sdk.SOURCE,
             json.dumps(self.cases), engine, sdk.SDK_DIGEST, str(resource), self.operation],
            cwd='/tmp', env=env, capture_output=True, text=True, timeout=180,
        )
        self.assertEqual(run.returncode, 0, run.stderr)
        expected = json.loads(run.stdout)
        for index, ((args, kwargs), reference) in enumerate(zip(self.cases, expected, strict=True)):
            with self.subTest(case=index, args=args, kwargs=kwargs):
                actual = invoke(owner, self.operation, args, kwargs)
                if lib and index in self.filter_errors:
                    compare_lib_exception(self, actual, reference, sdk.backend.Error,
                                          "libephemeris.exceptions.Error")
                else:
                    self.assertEqual(actual, reference)
        print(f'{engine} {self.operation} original invocations={len(self.cases)}')


class OracleSolarGlobalInvocationTests(GlobalInvocationOracle, unittest.TestCase):
    operation = 'sol_eclipse_when_glob'
    cases = CASES
    filter_errors = (16, 17)

    def test_selected_leb_invocation(self):
        self.compare_cases('libephemeris')

    def test_selected_swiss_invocation(self):
        self.compare_cases('swisseph')


if __name__ == '__main__':
    unittest.main()
