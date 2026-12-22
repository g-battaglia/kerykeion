"""Compare original raw eclipse inputs to the admitted SDK in RAM."""
import json
import os
from pathlib import Path
import struct
import subprocess
import tempfile
import warnings

import utc_sdk_support as sdk
from compatibility_paths import EPHE_DIR


AVAILABLE = sdk.ENGINE == 'swisseph' and sdk.SOURCE and sdk.SWISS_PYTHON and sdk.SDK_DIGEST
LIB_AVAILABLE = sdk.ENGINE == 'libephemeris' and sdk.LIB_PYTHON and sdk.SDK_DIGEST
OBSERVE = '''
def words(value):
    if type(value) is float:
        return ['f64', struct.pack('>d', value).hex()]
    if type(value) is int:
        return ['int', value]
    assert type(value) is tuple
    return ['tuple', [words(item) for item in value]]

def observe(owner, operation, case):
    with warnings.catch_warnings(record=True) as emitted:
        warnings.simplefilter('always')
        try:
            value = getattr(owner, operation)(*case)
        except Exception as error:
            record = {'error': qualified_exception_class(type(error))}
        else:
            record = {'value': words(value)}
    record['warnings'] = [[w.category.__name__, str(w.message)] for w in emitted]
    return record
'''
DRIVER = sdk.DRIVER + 'import struct\n' + OBSERVE + '''
if sys.argv[3] == 'libephemeris':
    ephe.set_calc_mode('leb')
    ephe.set_network_policy('sealed')
    ephe.set_precision_tier('base')
    ephe.set_leb_file(sys.argv[5])
    files = [Path(entry['path']) for entry in ephe.get_leb_inventory()['files']]
    assert files == [Path(sys.argv[5])], files
else:
    ephe.set_ephe_path(sys.argv[5])
operation = sys.argv[6]
print(json.dumps([observe(ephe, operation, case) for case in json.loads(sys.argv[2])]))
'''
_CONTEXT = {'struct': struct, 'warnings': warnings,
            'qualified_exception_class': sdk.qualified_exception_class}
exec(OBSERVE, _CONTEXT)
observe = _CONTEXT['observe']


def reference_records(test, python, engine, resource, operation, cases):
    """Authenticate the requested SDK even when the wheel was imported under the other engine."""
    env = {key: value for key, value in os.environ.items() if not key.startswith('KERYKEION_')}
    env.update(KERYKEION_BACKEND=engine, PYTHONDONTWRITEBYTECODE='1')
    result = subprocess.run(
        [python, '-I', '-B', '-c', DRIVER, sdk.SOURCE, json.dumps(cases),
         engine, sdk.sdk_digest(engine), str(resource), operation],
        cwd='/tmp', env=env, capture_output=True, text=True, timeout=240,
    )
    test.assertEqual(result.returncode, 0, 'admitted raw eclipse reference failed')
    return json.loads(result.stdout)


def compare_swiss(test, operation, cases):
    expected = reference_records(test, sdk.SWISS_PYTHON, 'swisseph', EPHE_DIR, operation, cases)
    owner = sdk.backend.ephe
    owner.select_swiss()
    owner.set_ephe_path(EPHE_DIR)
    test.addCleanup(owner.reopen)
    for index, (case, reference) in enumerate(zip(cases, expected, strict=True)):
        with test.subTest(operation=operation, case=index):
            actual = observe(owner, operation, case)
            test.assertEqual(actual, reference)
    print(f'Swiss {operation} exact cases={len(cases)}')


def compare_lib_exception(test, actual, reference, public_class, sdk_class):
    """Match the exact exception type declared by each of the two SDK surfaces."""
    test.assertEqual(actual["error"], sdk.qualified_exception_class(public_class))
    test.assertEqual(reference["error"], sdk_class)
    test.assertEqual(actual["warnings"], reference["warnings"])


def compare_lib(test, operation, cases, *, flags_index=None, flags_mask=None, filter_errors=()):
    """Send original operands unless the eclipse caller explicitly selects its flag convention."""
    admitted = cases
    if flags_index is not None:
        admitted = []
        for case in cases:
            operands = list(case)
            flags = operands[flags_index]
            if type(flags) in (int, bool) and -(1 << 31) <= flags < (1 << 31):
                operands[flags_index] = flags & flags_mask
            admitted.append(operands)
    image = Path(os.environ.get('KERYKEION_LEB_FILE', sdk.DATA)).resolve(strict=True)
    # select_leb binds one image. The SDK would also discover adjacent groups
    # if given the original path, so expose only this image to its worker.
    with tempfile.TemporaryDirectory() as directory:
        isolated = Path(directory) / image.name
        isolated.symlink_to(image)
        expected = reference_records(test, sdk.LIB_PYTHON, 'libephemeris', isolated, operation, admitted)
    owner = sdk.backend.ephe
    owner.select_leb(str(image))
    test.addCleanup(owner.reopen)
    test.assertEqual([Path(path) for path in owner.get_leb_inventory()['files']], [image])
    for index, (case, reference) in enumerate(zip(cases, expected, strict=True)):
        with test.subTest(operation=operation, case=index):
            actual = observe(owner, operation, case)
            if index in filter_errors:
                compare_lib_exception(test, actual, reference,
                                      sdk.backend.Error, "libephemeris.exceptions.Error")
            else:
                test.assertEqual(actual, reference)
    print(f'Lib {operation} cases={len(cases)}')


def compare_lib_instant(test, operation, cases):
    """Where/how pass only ephemeris bits."""
    compare_lib(test, operation, cases, flags_index=-1, flags_mask=7)


def compare_lib_search(test, operation, cases, *, filter_errors=()):
    """Search strips the ONE_TRY bit from raw eclipse flags."""
    compare_lib(test, operation, cases, flags_index=2 if operation.endswith('_loc') else 1,
                flags_mask=~32768, filter_errors=filter_errors)
