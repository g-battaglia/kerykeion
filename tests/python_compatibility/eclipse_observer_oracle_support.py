"""Run complete eclipse invocations on an admitted native reference."""

import json
import os
from pathlib import Path
import struct
import subprocess
import tempfile
import warnings

from compatibility_paths import EPHE_DIR
from raw_eclipse_sdk_support import OBSERVE, compare_lib_exception
import utc_sdk_support as sdk

INVOKE = """
def invoke(owner, operation, label, args, kwargs):
    def decode(value):
        if isinstance(value, list):
            return [decode(item) for item in value]
        if not isinstance(value, dict):
            return value
        tag = value['kind']
        if tag == 'mapping':
            return {0: 12.5, 1: 41.9, 2: 0.0}

        class Operand:
            def fail(self, stage):
                error = (SystemExit(f'original {label} exit') if tag == 'exit'
                         else RuntimeError(f'original {label} {stage}'))
                error.add_note(f'original {label} note')
                raise error

            def __float__(self): self.fail('real')
            def __index__(self): self.fail('index')
            def __and__(self, other): self.fail('bit')
            def __bool__(self): self.fail('bool')

        class Site(Operand):
            def __len__(self):
                if tag == 'len':
                    self.fail('len')
                return 3

            def __getitem__(self, index):
                self.fail('item')

        return Site() if tag in ('len', 'item') else Operand()

    with warnings.catch_warnings(record=True) as emitted:
        warnings.simplefilter('always')
        try:
            value = getattr(owner, operation)(*[decode(x) for x in args],
                                              **{k: decode(v) for k, v in kwargs.items()})
        except BaseException as error:
            record = {'error': qualified_exception_class(type(error))}
        else:
            sizes = ((20,) if operation.endswith('_how') else (10,) if operation.endswith('_glob') else (10, 20))
            assert type(value) is tuple and type(value[0]) is int
            assert tuple(map(len, value[1:])) == sizes
            assert all(type(word) is float for part in value[1:] for word in part)
            record = {'value': words(value)}
    record['warnings'] = [[w.category.__name__, str(w.message)] for w in emitted]
    return record
"""
DRIVER = sdk.DRIVER + 'import struct\n' + OBSERVE + INVOKE + """
if sys.argv[3] == 'libephemeris':
    ephe.set_calc_mode('leb')
    ephe.set_network_policy('sealed')
    ephe.set_precision_tier('base')
    primary = Path(sys.argv[5])
    ephe.set_leb_file(str(primary))
    expected = [primary]
    if sys.argv[8] == 'grouped':
        expected += [primary.with_name(f'base_{group}.leb2') for group in ('asteroids', 'exotics', 'apogee')]
    files = [Path(row['path']) for row in ephe.get_leb_inventory()['files']]
    assert files == expected, (files, expected)
else:
    ephe.set_ephe_path(sys.argv[5])
print(json.dumps([invoke(ephe, sys.argv[6], sys.argv[7], args, kwargs)
                  for args, kwargs in json.loads(sys.argv[2])]))
"""
_context = {'struct': struct, 'warnings': warnings,
            'qualified_exception_class': sdk.qualified_exception_class}
exec(OBSERVE + INVOKE, _context)
invoke = _context['invoke']

# Only these pinned Swiss Python wrappers pass the observer to py_seq2d.
SWISS_OBSERVER_INDEX = {
    'lun_eclipse_how': 1,
    'lun_eclipse_when_loc': 1,
    'lun_occult_when_loc': 2,
    'sol_eclipse_how': 1,
    'sol_eclipse_when_loc': 1,
}


def known_swiss_observer_crash(operation, args, kwargs):
    index = SWISS_OBSERVER_INDEX.get(operation)
    if index is None:
        return False
    observer = kwargs.get('geopos', args[index] if index < len(args) else None)
    return observer == {'kind': 'item'}


class EclipseObserverOracle:
    def swiss_diagnostic(self, args, kwargs, actual, reference):
        return False

    def lib_exception_classes(self, args, kwargs):
        return None

    def compare_cases(self, engine, cases, *, grouped=False):
        owner = sdk.backend.ephe
        lib = engine == 'libephemeris'
        resource = os.environ.get('KERYKEION_LEB_FILE', str(sdk.DATA)) if lib else EPHE_DIR
        self.addCleanup(owner.reopen)
        if lib and grouped:
            owner.select_leb_directory(Path(resource).parent, 'base')
        elif lib:
            owner.select_leb(resource)
        else:
            owner.select_swiss()
            owner.set_ephe_path(resource)
        env = {key: value for key, value in os.environ.items() if not key.startswith('KERYKEION_')}
        env['KERYKEION_BACKEND'] = engine
        # The recorded C reference terminates in py_seq2d on this operand.
        # Check the consumer callback without relaunching that process.
        candidate_only = {
            index for index, (args, kwargs) in enumerate(cases)
            if not lib and known_swiss_observer_crash(self.operation, args, kwargs)
        }
        reference_cases = [case for index, case in enumerate(cases) if index not in candidate_only]

        def reference(image):
            return subprocess.run(
                [sdk.LIB_PYTHON if lib else sdk.SWISS_PYTHON, '-I', '-B', '-c', DRIVER, sdk.SOURCE,
                 json.dumps(reference_cases), engine, sdk.sdk_digest(engine), str(image), self.operation, self.label,
                 'grouped' if grouped else 'single'],
                cwd='/tmp', env=env, capture_output=True, text=True, timeout=240,
            )

        # The SDK discovers adjacent files; select_leb opens only the named image.
        if lib and not grouped:
            with tempfile.TemporaryDirectory() as directory:
                isolated = Path(directory) / Path(resource).name
                isolated.symlink_to(Path(resource).resolve(strict=True))
                run = reference(isolated)
        else:
            run = reference(resource)
        self.assertEqual(run.returncode, 0, f'Pinned {engine} reference exited {run.returncode}\n{run.stderr}')
        records = json.loads(run.stdout)
        expected = dict(zip((i for i in range(len(cases)) if i not in candidate_only), records, strict=True))
        for index, (args, kwargs) in enumerate(cases):
            with self.subTest(case=index, args=args, kwargs=kwargs):
                actual = invoke(owner, self.operation, self.label, args, kwargs)
                if index in candidate_only:
                    self.assertEqual(actual, {"error": "builtins.RuntimeError", "warnings": []})
                    continue
                reference = expected[index]
                classes = self.lib_exception_classes(args, kwargs) if lib else None
                if classes:
                    compare_lib_exception(self, actual, reference, *classes)
                elif not lib and self.swiss_diagnostic(args, kwargs, actual, reference):
                    continue
                else:
                    self.assertEqual(actual, reference)
        print(f'{engine} {self.operation} original invocations={len(cases)} candidate-only={len(candidate_only)}')
