"""Compare complete fixed-star results in the original configured order."""

import inspect
import json
import math
import struct
import warnings

from configuration_setter_sdk_support import CONFIGURE, reference, sdk
from failures import qualified_exception_class



def star_failure(error):
    """Record the class and documented structured fields of a failed star query."""
    result = {"class": qualified_exception_class(type(error))}
    for key in ("star_id", "search_type", "missing_config"):
        if hasattr(error, key):
            result[key] = getattr(error, key)
    return result


def compare_star_error(test, actual, expected):
    if expected and expected["class"] == "libephemeris.exceptions.StarNotFoundError":
        test.assertEqual(actual, {
            **expected, "class": qualified_exception_class(sdk.backend.StarNotFoundError),
        })
    else:
        test.assertEqual(actual, expected)


def compare_missing_site(test, actual, expected):
    test.assertEqual(expected, {
        "class": "libephemeris.exceptions.ConfigurationError", "missing_config": "observer_location",
    })
    test.assertEqual(actual, {"class": qualified_exception_class(sdk.backend.Error)})


STAR_FAILURE = "\n" + inspect.getsource(star_failure) + "\n"


OBSERVE = """
def observe(owner, operation, args):
    args = list(args)
    if isinstance(args[0], dict):
        args[0] = bytes.fromhex(args[0]['bytes'])
    with warnings.catch_warnings(record=True) as emitted:
        warnings.simplefilter('always')
        try:
            result = getattr(owner, operation)(*args)
        except Exception as error:
            record = {'error': star_failure(error)}
        else:
            assert type(result) is tuple
            if operation.endswith('_mag'):
                magnitude, name = result
                assert type(magnitude) is float and type(name) is str
                record = {'result': [struct.pack('>d', magnitude).hex(), name]}
            else:
                coordinates, name, flags = result
                assert type(coordinates) is tuple and len(coordinates) == 6
                assert all(type(word) is float for word in coordinates)
                assert type(name) is str and type(flags) is int
                record = {'result': [struct.pack('>6d', *coordinates).hex(), name, flags]}
    record['warnings'] = [[item.category.__name__, str(item.message)] for item in emitted]
    return record
"""
DRIVER = sdk.DRIVER + CONFIGURE + "import struct\n" + STAR_FAILURE + OBSERVE + """
operation = sys.argv[6]
ephe.reset_session()
if operation.endswith('_mag'):
    ephe.close()
else:
    ephe.set_topo(12.5, 41.9, 100)
rows = []
for args, action in json.loads(sys.argv[2]):
    if action == 'reset':
        ephe.reset_session()
    elif action is not None:
        ephe.set_sid_mode(*action)
    rows.append(observe(ephe, operation, args))
print(json.dumps(rows))
"""
_context = {'struct': struct, 'warnings': warnings, 'star_failure': star_failure}
exec(OBSERVE, _context)
observe = _context['observe']


def compare_records(test, actual, expected):
    test.assertEqual(actual.keys(), expected.keys())
    test.assertEqual(actual['warnings'], expected['warnings'])
    if 'error' in expected:
        compare_star_error(test, actual['error'], expected['error'])
    else:
        test.assertEqual(actual['result'], expected['result'])


def compare_magnitudes(test, operation, queries):
    cases = [([query], None) for query in queries]
    owner, records = reference(test, 'libephemeris', cases, DRIVER, operation)
    owner.close()
    for (args, _), expected in zip(cases, records, strict=True):
        with test.subTest(operation=operation, query=args[0]):
            actual = json.loads(json.dumps(observe(owner, operation, args)))
            compare_records(test, actual, expected)
    test.assertTrue(owner.is_closed)
    print(f'{operation} queries={len(queries)}')


def compare_positions(test, operation, days, flags, modes, queries):
    cases = [((star, day, flag), None) for star in ('Spica', 'Sirius') for day in days for flag in flags]
    cases.extend((('Spica', day, flag), mode) for mode in modes for day in days for flag in (65538, 67842))
    cases.extend(((query, 2451545.0, 2), 'reset' if index == 0 else None)
                 for index, query in enumerate(queries))
    cases.append((('Spica', 2451545.0, 32770), None))
    owner, records = reference(test, 'libephemeris', cases, DRIVER, operation)
    sdk.backend.reset_ephemeris_session()
    owner.set_topo(12.5, 41.9, 100)
    maximum = 0.0
    for index, ((args, action), expected) in enumerate(zip(cases, records, strict=True)):
        if action == 'reset':
            sdk.backend.reset_ephemeris_session()
        elif action is not None:
            owner.set_sid_mode(*action)
        with test.subTest(operation=operation, case=index, args=args, action=action):
            actual = json.loads(json.dumps(observe(owner, operation, args)))
            if index == len(cases) - 1:
                test.assertEqual(actual['warnings'], expected['warnings'])
                compare_missing_site(test, actual['error'], expected['error'])
            elif 'result' in actual and 'result' in expected:
                actual_words, *actual_identity = actual.pop('result')
                expected_words, *expected_identity = expected.pop('result')
                test.assertEqual(actual_identity, expected_identity)
                test.assertEqual(actual, expected)
                for word, target in zip(struct.unpack('>6d', bytes.fromhex(actual_words)),
                                        struct.unpack('>6d', bytes.fromhex(expected_words)), strict=True):
                    delta = abs(word - target)
                    test.assertTrue(math.isfinite(delta))
                    maximum = max(maximum, delta)
                    test.assertLessEqual(delta, 1e-9)
            else:
                compare_records(test, actual, expected)
    print(f'{operation} cases={len(cases)} max_delta={maximum:.12g}')
