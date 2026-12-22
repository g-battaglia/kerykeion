"""Complete finite native star points/raw read and omission protocol against pinned source."""
import json
import logging
import math
import unittest
from unittest.mock import patch

from configuration_setter_sdk_support import reference as run_reference
from subject_star_sdk_support import SUBJECT_STAR_DRIVER
from kerykeion import AstrologicalSubjectFactory


DRIVER = SUBJECT_STAR_DRIVER + """
import logging
results=[]
for values,variant in json.loads(sys.argv[2]):
    calls=[];messages=[]
    original=ephe.fixstar_ut;mag=ephe.fixstar2_mag
    def read(query,jd,flags):
        calls.append([query,jd,flags])
        if query=='Sirius' and (variant=='ecliptic' or (variant=='equatorial' and flags & ephe.FLG_EQUATORIAL)):
            raise RuntimeError('optional raw '+variant)
        result=original(query,jd,flags)
        if variant=='short':return (result[0][:1],result[1],result[2])
        return result
    def metadata(query):
        calls.append([query,'mag'])
        if variant=='magnitude' and query=='Sirius':raise RuntimeError('optional magnitude')
        return mag(query)
    class Capture(logging.Handler):
        def emit(self,record):
            if record.getMessage().startswith('Could not calculate '):messages.append(record.getMessage())
    log=logging.getLogger('kerykeion.astrological_subject.factory');capture=Capture();log.addHandler(capture)
    try:
        with patch.object(ephe,'fixstar_ut',side_effect=read),patch.object(ephe,'fixstar2_mag',side_effect=metadata):
            result=AstrologicalSubjectFactory.from_birth_data(**values)
    finally:log.removeHandler(capture)
    results.append({'points':[p.model_dump(mode='json') for p in result.fixed_stars], 'calls':calls,'messages':messages})
print(json.dumps(results))
"""


class SubjectStarPositionOracle(unittest.TestCase):
    def test_complete_points_and_raw_pair_protocol(self):
        cases = []
        for year, month, day in ((2000, 1, 1), (2023, 6, 15)):
            for mode in ({'zodiac_type': 'Tropical'},
                         {'zodiac_type': 'Sidereal', 'sidereal_mode': 'LAHIRI'},
                         {'zodiac_type': 'Sidereal', 'sidereal_mode': 'USER',
                          'custom_ayanamsa_t0': 2451545.0, 'custom_ayanamsa_ayan_t0': 23.5}):
                values = dict(name='Magnitude oracle', year=year, month=month,
                              day=day, hour=14, minute=30, lng=12.5, lat=41.9,
                              tz_str='Europe/Rome', online=False, active_points=['Sun'],
                              active_fixed_stars=[' Sirius ', 'Regulus', 'Sirius', '', 'Regulus'], **mode)
                cases.extend((values, variant) for variant in ('ordinary', 'ecliptic', 'equatorial', 'magnitude', 'short'))
        owner, expected = run_reference(self, 'libephemeris', cases, DRIVER)
        maximum = 0.0
        fields = words = points = protocol_misses = 0
        mismatches = []
        for index, ((values, fail), source) in enumerate(zip(cases, expected, strict=True)):
            original = owner.fixstar_ut
            mag = owner.fixstar2_mag
            calls = []; messages = []
            def read(query, jd, flags):
                calls.append([query, jd, flags])
                if query == 'Sirius' and (fail == 'ecliptic' or (fail == 'equatorial' and flags & owner.FLG_EQUATORIAL)):
                    raise RuntimeError('optional raw ' + fail)
                result = original(query, jd, flags)
                if fail == 'short': return (result[0][:1], result[1], result[2])
                return result
            def metadata(query):
                calls.append([query, 'mag'])
                if fail == 'magnitude' and query == 'Sirius': raise RuntimeError('optional magnitude')
                return mag(query)
            class Capture(logging.Handler):
                def emit(self, record):
                    if record.getMessage().startswith('Could not calculate '): messages.append(record.getMessage())
            log = logging.getLogger('kerykeion.astrological_subject.factory')
            capture = Capture(); log.addHandler(capture)
            try:
                with patch.object(owner, 'fixstar_ut', side_effect=read), patch.object(owner, 'fixstar2_mag', side_effect=metadata):
                    result = AstrologicalSubjectFactory.from_birth_data(**values)
            finally: log.removeHandler(capture)
            actual = [p.model_dump(mode='json') for p in result.fixed_stars]
            if calls != source['calls'] or messages != source['messages']:
                protocol_misses += 1
            if len(actual) != len(source['points']): mismatches.append((index, 'count')); continue
            for point, reference in zip(actual, source['points']):
                points += 1
                if point.keys() != reference.keys(): mismatches.append((index, 'schema'))
                for field, b in reference.items():
                    fields += 1
                    a = point.get(field)
                    if isinstance(a, (int, float)) and isinstance(b, float):
                        words += 1
                        if not math.isfinite(a) or not math.isfinite(b):
                            if a != b: mismatches.append((index, field))
                        else:
                            delta = abs(a-b); maximum = max(maximum, delta)
                            if delta > 1e-9: mismatches.append((index, field))
                    elif a != b: mismatches.append((index, field))
        print(f'subject raw stars: cases={len(cases)}, points={points}, fields={fields}, '
              f'float_words={words}, max_delta={maximum:.12e}, protocol_misses={protocol_misses}, '
              f'field_misses={len(mismatches)}, missing_fields={sorted({key for _,key in mismatches})}', flush=True)
        self.assertFalse(protocol_misses or mismatches, 'complete star point/magnitude protocol mismatch')


if __name__ == '__main__':
    unittest.main()
