"""Compare public configuration setters against the selected admitted SDK."""

import json
import math
import os
from pathlib import Path
import subprocess
import tempfile
import warnings

from compatibility_paths import EPHE_DIR, SUBJECT_FACTORY_BY_FACADE
import utc_sdk_support as sdk

OBSERVE = """
def decode(value, label):
    if not isinstance(value, dict):
        return value

    class Refuse:
        def __float__(self):
            kind = SystemExit if value['kind'] == 'exit' else RuntimeError
            detail = 'exit' if value['kind'] == 'exit' else 'failure'
            error = kind(f'original {label} {detail}')
            error.add_note(f'original {label} note')
            error.add_note("while processing 'value'")
            raise error

    return Refuse()

def observe(owner, operation, label, args, kwargs):
    with warnings.catch_warnings(record=True) as emitted:
        warnings.simplefilter('always')
        try:
            value = getattr(owner, operation)(*[decode(item, label) for item in args],
                                              **{key: decode(item, label) for key, item in kwargs.items()})
            record = {'value': value}
        except BaseException as error:
            record = {'error': qualified_exception_class(type(error))}
    record['warnings'] = [[item.category.__name__, str(item.message)] for item in emitted]
    return record
"""
CONFIGURE = """
if sys.argv[3] == 'libephemeris':
    ephe.set_calc_mode('leb')
    ephe.set_network_policy('sealed')
    ephe.set_precision_tier('base')
    ephe.set_leb_file(sys.argv[5])
else:
    ephe.set_ephe_path(sys.argv[5])
"""

# Run only after sdk.DRIVER has identified the facade, SDK version and image.
# Verify both the bytes before import and the module Python actually resolved.
SUBJECT_IMPORT = f"factory_by_facade = {SUBJECT_FACTORY_BY_FACADE!r}\n" + """
root = Path(sys.argv[1]).resolve(strict=True)
factory_path = root / 'kerykeion/astrological_subject/factory.py'
if hashlib.sha256(factory_path.read_bytes()).hexdigest() != factory_by_facade[facade]:
    raise ValueError('Subject factory does not match the reference facade')
sys.path.insert(0, str(root))
from kerykeion import AstrologicalSubjectFactory
from kerykeion.ephemeris_backend.backend import BACKEND_NAME
import kerykeion.astrological_subject.factory as factory
assert BACKEND_NAME == 'libephemeris'
assert Path(factory.__file__).resolve(strict=True) == factory_path
assert AstrologicalSubjectFactory is factory.AstrologicalSubjectFactory
"""

DRIVER = sdk.DRIVER + CONFIGURE + OBSERVE + """
print(json.dumps([observe(ephe, sys.argv[6], sys.argv[7], args, kwargs)
                  for args, kwargs in json.loads(sys.argv[2])]))
"""
_context = {'warnings': warnings, 'qualified_exception_class': sdk.qualified_exception_class}
exec(OBSERVE, _context)
observe = _context['observe']


def reference(test, engine, cases, driver, *operands, analytical=True, timeout=120):
    owner = sdk.backend.ephe
    test.addCleanup(sdk.backend.reset_ephemeris_session)
    test.addCleanup(owner.reopen)
    if engine == 'libephemeris':
        resource = os.environ.get('KERYKEION_LEB_FILE', str(sdk.DATA))
        owner.select_leb(resource)
        python = sdk.LIB_PYTHON
    else:
        resource = EPHE_DIR
        if analytical:
            owner.select_analytical()
        else:
            owner.select_swiss()
        owner.set_ephe_path(resource)
        python = sdk.SWISS_PYTHON
    env = {key: value for key, value in os.environ.items() if not key.startswith('KERYKEION_')}
    env['KERYKEION_BACKEND'] = engine
    run = subprocess.run(
        [python, '-I', '-B', '-c', driver, sdk.SOURCE, json.dumps(cases),
         engine, sdk.sdk_digest(engine), resource, *operands],
        cwd='/tmp', env=env, capture_output=True, text=True, timeout=timeout,
    )
    test.assertEqual(run.returncode, 0, run.stderr)
    return owner, json.loads(run.stdout)


# The SDK discovers groups under <data root>/leb at import. Its path setter
# alone does not select the root, and a named image may load its companions.
# Only the workers that switch between these two modes need this setup.
LEB_DRIVER = """
import os, sys
from pathlib import Path
image = Path(sys.argv[5]).absolute()
os.environ['LIBEPHEMERIS_DATA_DIR'] = str(image.parent.parent)
os.environ.pop('LIBEPHEMERIS_LEB', None)
""" + sdk.DRIVER + """
def select_images(grouped):
    if grouped:
        ephe.set_ephe_path(str(image.parent))
        ephe.set_leb_file(None)
    else:
        ephe.set_leb_file(sys.argv[6])
    files = [Path(row['path']) for row in ephe.get_leb_inventory()['files']]
    if grouped:
        tiers = ('base', 'medium', 'extended')
        selected = tiers[:tiers.index(ephe.get_precision_tier()) + 1]
        expected = [image.parent / f'{tier}_{group}.leb2' for tier in selected
                    for group in ('core', 'asteroids', 'exotics', 'apogee')]
    else:
        expected = [Path(sys.argv[6])]
    assert files == expected, (files, expected)
"""


def leb_reference(test, cases, driver, *, timeout=120):
    """Keep a single-image alias alive while the worker switches to and from grouped data."""
    data = Path(os.environ.get('KERYKEION_LEB_FILE', str(sdk.DATA)))
    with tempfile.TemporaryDirectory() as scratch:
        alias = Path(scratch) / data.name
        alias.symlink_to(data.resolve(strict=True))
        return reference(test, 'libephemeris', cases, LEB_DRIVER + driver, str(alias), timeout=timeout)


def compare(test, engine, operation, label, cases):
    owner, records = reference(test, engine, cases, DRIVER, operation, label)
    for (args, kwargs), expected in zip(cases, records, strict=True):
        with test.subTest(engine=engine, operation=operation, args=args, kwargs=kwargs):
            test.assertEqual(observe(owner, operation, label, args, kwargs), expected)
    print(f'{engine} {operation} cases={len(cases)}')


def compare_swiss_modes(test, cases):
    driver = sdk.DRIVER + CONFIGURE + """
rows = []
for args, kwargs in json.loads(sys.argv[2]):
    ephe.set_sid_mode(*args, **kwargs)
    value = ephe.get_ayanamsa_ut(2451545.0)
    rows.append((type(value).__name__, value))
print(json.dumps(rows))
"""
    owner, records = reference(test, 'swisseph', cases, driver)
    for (args, kwargs), (kind, expected) in zip(cases, records, strict=True):
        with test.subTest(args=args, kwargs=kwargs):
            owner.set_sid_mode(*args, **kwargs)
            value = owner.get_ayanamsa_ut(2451545.0)
            test.assertEqual(type(value).__name__, kind)
            test.assertTrue(math.isfinite(value))
            test.assertLessEqual(abs(value - expected), 1e-9)
