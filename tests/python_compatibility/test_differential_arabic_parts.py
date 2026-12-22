"""Public Lot formulas and their default calculation with one synthetic ephemeris."""

import inspect
import json
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from failures import qualified_exception_class
from installed_charts_support import differential
from test_differential_subjects import SubjectEphe, subject_provider


class LotEphe(SubjectEphe):
    def __init__(self, *, diurnal=True):
        super().__init__()
        self.diurnal = diurnal

    def azalt(self, *arguments):
        altitude = 5.0 if self.diurnal else -5.0
        return 0.0, altitude, altitude

    def sun_altitude(self, *arguments):
        return 5.0 if self.diurnal else -5.0


def snapshot():
    from kerykeion.astrological_subject import factory

    original = factory.ARABIC_PARTS_CONFIG
    lots = list(original)
    base_points = ['Sun', 'Moon', 'Mercury', 'Venus', 'Jupiter', 'Saturn', 'Ascendant']
    output = {}

    def birth(*, selected=None, iso=False, **options):
        arguments = dict(name='Synthetic configured Lots', city='Manual', nation='XX',
                         lng=0.0, lat=45.0, tz_str='UTC', online=False,
                         active_points=base_points + (lots if selected is None else selected),
                         calculate_lunar_phase=False)
        arguments.update(options)
        if iso:
            return factory.AstrologicalSubjectFactory.from_iso_utc_time(
                iso_utc_time='2000-01-03T12:34:17Z', **arguments)
        return factory.AstrologicalSubjectFactory.from_birth_data(
            year=2000, month=1, day=3, hour=12, minute=34, seconds=17, **arguments)

    def projection(model):
        return {'active_points': model.active_points, 'is_diurnal': model.is_diurnal,
                'lots': {name: None if getattr(model, name.lower()) is None else {
                    'value': getattr(model, name.lower()).model_dump(mode='json'),
                    'fields_set': sorted(getattr(model, name.lower()).model_fields_set),
                } for name in lots}}

    def observe(label, *, diurnal, iso, selected=None):
        with subject_provider(LotEphe(diurnal=diurnal)):
            try:
                output[label] = {'value': projection(birth(iso=iso, selected=selected))}
            except Exception as error:
                output[label] = {'error': qualified_exception_class(type(error))}

    declarations = []
    for name, configuration in original.items():
        formulas = {}
        for key, formula in configuration.items():
            if key != 'required':
                values = []
                for args in ((120, 100, 150), (120.0, 100.0, 150.0),
                             (120, 100.0, 150), (True, 2, 3), (-1.25, 0.0, 3.5)):
                    value = formula(*args)
                    values.append([value, type(value).__name__])
                formulas[key] = {'signature': str(inspect.signature(formula)), 'values': values}
        declarations.append([name, list(configuration), configuration['required'], formulas])
    output['public/declarations'] = declarations
    for diurnal in (True, False):
        observe(f'birth/{diurnal}', diurnal=diurnal, iso=False)
        observe(f'iso/{diurnal}', diurnal=diurnal, iso=True)
        observe(f'fortune/{diurnal}', diurnal=diurnal, iso=False, selected=['Pars_Fortunae'])

    return output


class PublicArabicPartsDifferential(unittest.TestCase):
    def test_default_lots_and_public_formulas_match_reference(self):
        differential(self, Path(__file__))


if __name__ == '__main__':
    if '--snapshot' in sys.argv:
        sys.path.insert(0, sys.argv[-1])
        print(json.dumps(snapshot(), ensure_ascii=True))
    else:
        unittest.main()
