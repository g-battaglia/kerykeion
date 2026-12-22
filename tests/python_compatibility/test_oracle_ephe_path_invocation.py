"""Selected SDK path admission, callback order and observable state."""

import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from compatibility_paths import SWISS_DIR, real_backend
from configuration_setter_sdk_support import CONFIGURE, reference, sdk
from test_public_ephe_path_invocation import wraps_provider

CASES = [([], {}), ([None], {}), ([], {'path': None}), ([''], {}),
         ([{'kind': 'missing'}], {}), ([{'kind': 'empty'}], {}), ([0], {}), ([1], {}),
         ([False], {}), ([True], {}), ([0.5], {}), ([[]], {}),
         ([[0]], {}), ([{'kind': 'bytes'}], {}), ([{'kind': 'path'}], {}),
         ([{'kind': 'fspath_error'}], {}), ([{'kind': 'bool_error'}], {}),
         ([{'kind': 'eq_error'}], {}), ([], {'bad': 0}), ([None, 0], {}),
         ([None], {'path': None}), ([], {'path': None, 'bad': 0}),
         (['a\0b'], {}), (['\ud800'], {})]
PROTOCOL = '''
import warnings
events=[]
def decode(value):
 if isinstance(value,list):return [decode(x) for x in value]
 if not isinstance(value,dict):return value
 class Probe:
  def __eq__(self,other):
   events.append('eq')
   if value['kind']=='eq_error':
    e=RuntimeError('original equality failure');raise e
   return False
  def __bool__(self):
   events.append('bool')
   if value['kind']=='bool_error':
    e=RuntimeError('original boolean failure');raise e
   return True
  def __fspath__(self):
   events.append('fspath')
   if value['kind']=='fspath_error':
    e=RuntimeError('original path failure');raise e
   return missing
 if value['kind']=='missing':return missing
 if value['kind']=='empty':return str(Path(missing).parent)
 if value['kind']=='bytes':return missing.encode()
 if value['kind']=='path':return Path(missing)
 return Probe()
def capture(ephe,args,kwargs):
 events.clear();args=[decode(x) for x in args];kwargs={k:decode(v) for k,v in kwargs.items()}
 with warnings.catch_warnings(record=True) as notices:
  warnings.simplefilter('always')
  try:
   value=ephe.set_ephe_path(*args,**kwargs);row={'value':value,'type':type(value).__name__}
  except Exception as error:row={'error':qualified_exception_class(type(error))}
 row['warnings']=[[type(w.message).__name__,str(w.message)] for w in notices]
 row['events']=events.copy()
 return row
'''

DRIVER = sdk.DRIVER + CONFIGURE + PROTOCOL + """
missing = sys.argv[6]
rows = []
for args, kwargs in json.loads(sys.argv[2]):
    ephe.set_ephe_path(None)
    rows.append(capture(ephe, args, kwargs))
print(json.dumps(rows))
"""
SESSION_DRIVER = sdk.DRIVER + """
if sys.argv[3] == 'libephemeris':
    # sdk.DRIVER already admitted this facade, its paired SDK and native digest.
    sys.path.insert(0, str(source))
from kerykeion.ephemeris_backend import backend
from kerykeion.ephemeris_backend.backend import ephe, ephemeris_session
assert backend.BACKEND_NAME == sys.argv[3]
assert Path(backend.__file__).resolve() == (source / 'kerykeion/ephemeris_backend/backend.py').resolve()
calls = []
ephe.set_ephe_path = lambda value: calls.append(['path', value])
ephe.set_topo = lambda *values: calls.append(['topo', values])
ephe.set_sid_mode = lambda *values: calls.append(['mode', values])
with ephemeris_session(**json.loads(sys.argv[2])) as flags:
    row = {'calls': calls.copy(), 'flags': flags}
print(json.dumps(row))
"""
CATALOG_DRIVER = sdk.DRIVER + """
rows = []
for path in json.loads(sys.argv[2]):
    ephe.close()
    ephe.set_ephe_path(path)
    if path is None:
        # The v1 query gives the native missing-file diagnostic safely.
        ephe.set_ephe_path('.:/users/ephe2/:/users/ephe/')
        try:
            ephe.fixstar_mag('1')
        except swisseph.Error as error:
            rows.append({'preflight': qualified_exception_class(type(error))})
        else:
            raise AssertionError('default path unexpectedly supplied a catalog')
    else:
        rows.append({'value': ephe.fixstar2_mag('Spica')})
print(json.dumps(rows))
"""


class OracleEphePathInvocationTests(unittest.TestCase):
    def compare(self, engine):
        with tempfile.TemporaryDirectory() as directory:
            missing = str(Path(directory) / 'missing')
            cases = CASES
            owner, expected = reference(self, engine, cases, DRIVER, missing)
            scope = {'Path': Path, 'missing': missing, 'qualified_exception_class': sdk.qualified_exception_class}
            exec(PROTOCOL, scope)
            for (args, kwargs), wanted in zip(cases, expected, strict=True):
                with self.subTest(engine=engine, args=args, kwargs=kwargs):
                    owner.set_ephe_path(None)
                    original = owner.ephe_path
                    actual = scope['capture'](owner, args, kwargs)
                    self.assertEqual(actual, wanted)
                    if 'error' in actual:
                        self.assertEqual(owner.ephe_path, original)
                    elif engine == 'libephemeris' and args and isinstance(args[0], dict):
                        path = directory if args[0]['kind'] == 'empty' else missing
                        self.assertEqual(owner.ephe_path, path)
            self.assertFalse(Path(missing).exists())
        print(f'{engine} set_ephe_path cases={len(cases)}')

    def test_selected_leb(self):
        self.compare('libephemeris')
        if os.name != 'posix':
            return
        with tempfile.TemporaryDirectory() as directory:
            path = os.fsdecode(os.fsencode(directory) + b'/missing-\xff')
            alternate = os.fsdecode(os.fsencode(directory) + b'/other-\xfe')
            owner, outcomes = reference(self, 'libephemeris', [([path], {}), ([alternate], {})],
                                        DRIVER, str(Path(directory) / 'unused'))
            self.assertEqual(outcomes, [{'value': None, 'type': 'NoneType', 'warnings': [], 'events': []}] * 2)
            self.addCleanup(owner.set_ephe_path, None)
            owner.close()
            self.assertIsNone(owner.set_ephe_path(Path(path)))
            self.assertTrue(owner.is_closed)
            self.assertEqual(os.fsencode(owner.ephe_path), os.fsencode(path))
            owner.reopen()
            before = owner.data_identity()
            with sdk.backend.ephemeris_session():
                self.assertEqual(owner.current_config.ephe_path, path)
            with sdk.backend.ephemeris_session(ephe_path=Path(alternate)):
                self.assertEqual(owner.current_config.ephe_path, alternate)
                self.assertEqual(owner.ephe_path, alternate)
                self.assertEqual(owner.data_identity(), before)
            self.assertEqual(os.fsencode(owner.ephe_path), os.fsencode(path))
            self.assertEqual(owner.data_identity(), before)
            self.assertIsNone(owner.set_ephe_path(path + '/'))
            self.assertEqual(owner.ephe_path, path + '/')

    def test_selected_swiss(self):
        self.compare('swisseph')

    def test_session_path_setter_order_matches_selected_source(self):
        with tempfile.TemporaryDirectory() as directory:
            options = dict(ephe_path=str(Path(directory) / 'missing'),
                           perspective_type='Topocentric', topo=(12.5, 41.9, 0),
                           zodiac_type='Sidereal', sidereal_mode='LAHIRI')
            owner, expected = reference(self, real_backend(), options, SESSION_DRIVER)
            calls = []
            with patch.object(sdk.backend, 'ephe', wraps_provider(owner, calls)):
                with sdk.backend.ephemeris_session(**options) as flags:
                    self.assertEqual(json.loads(json.dumps({'calls': calls, 'flags': flags})), expected)

    def test_actual_swiss_catalog_and_default_reset(self):
        catalog = SWISS_DIR
        self.assertTrue((Path(catalog) / 'sefstars.txt').is_file())
        paths = [catalog, None, catalog]
        owner, records = reference(self, 'swisseph', paths, CATALOG_DRIVER)
        for path, expected in zip(paths, records, strict=True):
            owner.close()
            owner.set_ephe_path(path)
            self.assertTrue(owner.is_closed)
            owner.reopen()
            if path is None:
                with self.assertRaises(sdk.backend.Error) as caught:
                    owner.fixstar2_mag('Spica')
                self.assertEqual(expected['preflight'], 'swisseph.Error')
                self.assertIs(type(caught.exception), sdk.backend.Error)
            else:
                magnitude, name = owner.fixstar2_mag('Spica')
                self.assertIs(type(magnitude), float)
                self.assertIs(type(name), str)
                self.assertEqual(name, expected['value'][1])
                self.assertAlmostEqual(magnitude, expected['value'][0], delta=1e-9)


if __name__ == '__main__':
    unittest.main()
