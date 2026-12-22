"""Finite full discovery models and raw/trace protocol; reference values stay in RAM."""
import logging
import math
import os
import unittest
from unittest.mock import patch

from configuration_setter_sdk_support import reference as run_reference, sdk
from subject_star_sdk_support import SUBJECT_STAR_DRIVER
from kerykeion import AstrologicalSubjectFactory
from kerykeion.fixed_stars.factory import FixedStarDiscoveryFactory

backend = sdk.backend
DRIVER = SUBJECT_STAR_DRIVER + """
import logging
from kerykeion.fixed_stars.factory import FixedStarDiscoveryFactory
import kerykeion.fixed_stars.factory as factory
from kerykeion.schemas.models import AstrologicalSubjectModel
assert Path(factory.__file__).resolve(strict=True) == discovery_path
results=[]
requests=json.loads(sys.argv[2])
for payload,orb in requests:
    subject=AstrologicalSubjectModel.model_validate(payload)
    token=ephe.start_tracing()
    try:
        ephe.calc_ut(subject.julian_day,0)
        parent=ephe.get_trace_results()
        with patch.object(ephe,'fixstar_ut',wraps=ephe.fixstar_ut) as raw:
            points=FixedStarDiscoveryFactory.find_prominent_stars(subject,orb=orb)
        restored=ephe.get_trace_results()==parent
        ephe.calc_ut(subject.julian_day,1)
        live=set(ephe.get_trace_results())=={0,1}
        results.append({'points':[p.model_dump(mode='json') for p in points],
            'calls':[list(c.args) for c in raw.call_args_list],
            'restored':restored,'parent_live':live})
    finally:
        if LIB_SDK_BY_FACADE[facade] == '4.0.0':
            token.var.reset(token)
        else:
            token.reset()
subject=AstrologicalSubjectModel.model_validate(requests[0][0])
readings={flag:ephe.fixstar_ut('Sirius',subject.julian_day,flag) for flag in (258,2306)}
messages=[]
class Handler(logging.Handler):
    def emit(self,record): messages.append(record.getMessage())
handler=Handler(level=logging.WARNING);factory.logger.addHandler(handler)
def read(name,jd,flag):
    if name=='Regulus': raise RuntimeError('catalog probe')
    return readings[flag]
warnings=[]
with patch.object(factory,'BACKEND_NAME','swisseph'),patch.object(factory,'EPHE_DATA_PATH','/tmp/explicit-no-star-catalog'),patch.object(factory,'_swisseph_catalog_warning_emitted',False):
    for empty in (False,False,True,True):
        messages.clear()
        effect=RuntimeError('no catalog') if empty else read
        with patch.object(ephe,'fixstar_ut',side_effect=effect):
            FixedStarDiscoveryFactory.find_prominent_stars(subject,orb=180)
        warnings.append(list(messages))
factory.logger.removeHandler(handler)
print(json.dumps({'numeric':results,'warnings':warnings}))
"""


def actual_result(subject, orb):
    with backend.ephemeris_trace():
        backend.ephe.calc_ut(subject.julian_day, 0)
        parent = backend.ephe.get_trace_results()
        with patch.object(backend.ephe, 'fixstar_ut', wraps=backend.ephe.fixstar_ut) as raw:
            points = FixedStarDiscoveryFactory.find_prominent_stars(subject, orb=orb)
        restored = backend.ephe.get_trace_results() == parent
        backend.ephe.calc_ut(subject.julian_day, 1)
        live = set(backend.ephe.get_trace_results()) == {0, 1}
        return {'points': [p.model_dump(mode='json') for p in points],
                'calls': [list(c.args) for c in raw.call_args_list],
                'restored': restored, 'parent_live': live}


class DiscoveryOracle(unittest.TestCase):
    def test_full_models_raw_masks_order_and_nested_trace(self):
        backend.ephe.select_leb(os.environ.get('KERYKEION_LEB_FILE', str(sdk.DATA)))
        subjects = []
        for date in ((2000, 1, 1, 12, 0), (2023, 6, 15, 14, 30)):
            for mode in ({'zodiac_type': 'Tropical'},
                         {'zodiac_type': 'Sidereal', 'sidereal_mode': 'LAHIRI'},
                         {'zodiac_type': 'Sidereal', 'sidereal_mode': 'USER',
                          'custom_ayanamsa_t0': 2451545.0, 'custom_ayanamsa_ayan_t0': 23.5}):
                year, month, day, hour, minute = date
                subjects.append(AstrologicalSubjectFactory.from_birth_data(
                    name='Discovery oracle', year=year, month=month, day=day,
                    hour=hour, minute=minute, lng=12.5, lat=41.9,
                    tz_str='Europe/Rome', online=False,
                    active_points=['Sun', 'Moon', 'Mercury', 'Ascendant'], **mode))
        cases = [(s, orb) for s in subjects for orb in (0, 1, 2, 20, 180)]
        payload = [(s.model_dump(mode='json'), orb) for s, orb in cases]
        _, oracle = run_reference(self, 'libephemeris', payload, DRIVER)
        expected = oracle['numeric']
        self.assertEqual(len(expected), len(cases))
        words = fields = points = 0
        maximum = 0.0
        mismatches = []
        for index, ((subject, orb), reference) in enumerate(zip(cases, expected, strict=True)):
            actual = actual_result(subject, orb)
            for field in ('calls', 'restored', 'parent_live'):
                if actual[field] != reference[field]:
                    mismatches.append((index, field))
            self.assertTrue(actual['restored'] and actual['parent_live'], 'parent trace not retained')
            if len(actual['points']) != len(reference['points']):
                mismatches.append((index, 'count'))
                continue
            for result, source in zip(actual['points'], reference['points'], strict=True):
                points += 1
                if result.keys() != source.keys():
                    mismatches.append((index, 'schema'))
                for key in source:
                    fields += 1
                    a, b = result.get(key), source[key]
                    if isinstance(b, float) and isinstance(a, (int, float)):
                        words += 1
                        if not math.isfinite(a) or not math.isfinite(b):
                            if a != b:
                                mismatches.append((index, key))
                        else:
                            delta = abs(a - b)
                            maximum = max(maximum, delta)
                            if delta > 1e-9:
                                mismatches.append((index, key))
                    elif a != b:
                        mismatches.append((index, key))
        print(f'discovery: cases={len(cases)}, points={points}, fields={fields}, '
              f'float_words={words}, max_delta={maximum:.12e}, mismatches={len(mismatches)}', flush=True)
        self.assertFalse(mismatches[:20], 'full discovery model/raw/trace protocol mismatch')

        import kerykeion.fixed_stars.factory as factory
        subject = subjects[0]
        readings = {flag: backend.ephe.fixstar_ut('Sirius', subject.julian_day, flag)
                    for flag in (258, 2306)}

        messages = []
        class Handler(logging.Handler):
            def emit(self, record): messages.append(record.getMessage())
        handler = Handler(level=logging.WARNING)
        logger = logging.getLogger(factory.__name__)
        logger.addHandler(handler)
        def read(name, jd, flag):
            if name == 'Regulus':
                raise RuntimeError('catalog probe')
            return readings[flag]
        warnings = []
        try:
            with patch.object(factory, 'BACKEND_NAME', 'swisseph'), \
                 patch.object(factory, 'EPHE_DATA_PATH', '/tmp/explicit-no-star-catalog'):
                for empty in (False, False, True, True):
                    messages.clear()
                    effect = RuntimeError('no catalog') if empty else read
                    with patch.object(backend.ephe, 'fixstar_ut', side_effect=effect):
                        FixedStarDiscoveryFactory.find_prominent_stars(subject, orb=180)
                    warnings.append(list(messages))
        finally:
            logger.removeHandler(handler)
        self.assertEqual(warnings, oracle['warnings'])
        self.assertEqual([len(row) for row in warnings], [1, 0, 1, 1])
        print('discovery warning protocol: scans=4, messages=3, exact=True', flush=True)


if __name__ == '__main__':
    unittest.main()
