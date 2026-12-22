"""Finite complete native star points/optional magnitude protocol against immutable source."""
import json
import math
import unittest
from unittest.mock import patch


from configuration_setter_sdk_support import reference as run_reference
from subject_star_sdk_support import SUBJECT_STAR_DRIVER
from kerykeion import AstrologicalSubjectFactory


DRIVER = SUBJECT_STAR_DRIVER + """
results=[]
for values,fail in json.loads(sys.argv[2]):
    original=ephe.fixstar2_mag
    def read(query):
        if fail and query=='Sirius':raise RuntimeError('optional magnitude')
        return original(query)
    with patch.object(ephe,'fixstar2_mag',side_effect=read) as getter:
        result=AstrologicalSubjectFactory.from_birth_data(**values)
    results.append({'points':[p.model_dump(mode='json') for p in result.fixed_stars],
                    'queries':[list(c.args) for c in getter.call_args_list]})
print(json.dumps(results))
"""


class SubjectMagnitudeOracle(unittest.TestCase):
    def test_complete_points_and_optional_metadata_protocol(self):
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
                cases.extend([(values, False), (values, True)])
        owner, expected = run_reference(self, 'libephemeris', cases, DRIVER)
        maximum = 0.0
        fields = words = points = protocol_misses = 0
        mismatches = []
        for index, ((values, fail), source) in enumerate(zip(cases, expected, strict=True)):
            original = owner.fixstar2_mag
            def read(query):
                if fail and query == 'Sirius': raise RuntimeError('optional magnitude')
                return original(query)
            with patch.object(owner, 'fixstar2_mag', side_effect=read) as getter:
                result = AstrologicalSubjectFactory.from_birth_data(**values)
            actual = [p.model_dump(mode='json') for p in result.fixed_stars]
            if [list(c.args) for c in getter.call_args_list] != source['queries']:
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
        print(f'subject magnitude: cases={len(cases)}, points={points}, fields={fields}, '
              f'float_words={words}, max_delta={maximum:.12e}, protocol_misses={protocol_misses}, '
              f'field_misses={len(mismatches)}, missing_fields={sorted({key for _,key in mismatches})}', flush=True)
        self.assertFalse(protocol_misses or mismatches, 'complete star point/magnitude protocol mismatch')


if __name__ == '__main__':
    unittest.main()
