"""Public canonical model validation with manual data and no astronomy."""

import copy
from datetime import datetime, timezone
import json
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from installed_charts_support import subject
from installed_differential import differential


def snapshot():
    from pydantic import ValidationError
    from kerykeion.schemas import models as m
    from kerykeion.utilities.core import calculate_moon_phase

    result = {}

    def canonical(value):
        if isinstance(value, datetime):
            return {'datetime': value.isoformat()}
        if isinstance(value, Exception):
            return [type(value).__name__, str(value)]
        if hasattr(value, 'model_dump'):
            return {'model': type(value).__name__, 'fields': value.model_dump(mode='json'),
                    'fields_set': sorted(value.model_fields_set)}
        if isinstance(value, dict):
            return {key: canonical(item) for key, item in value.items()}
        if isinstance(value, (tuple, list)):
            return [canonical(item) for item in value]
        return value

    def observe(name, call):
        try:
            result[name] = {'value': canonical(call())}
        except ValidationError as error:
            result[name] = {'title': error.title, 'errors': canonical(error.errors(include_url=False)),
                            'text': str(error), 'cause': canonical(error.__cause__),
                            'context': canonical(error.__context__)}
        except Exception as error:
            result[name] = {'error': [type(error).__name__, str(error)]}

    lunar = calculate_moon_phase(100.0, 10.0).model_dump(mode='python')
    for degree in (0, 90.0, 180, 270.0, -1.0, 361, '90.0', True):
        def legacy_lunar(degree=degree):
            payload = {**lunar, 'degrees_between_s_m': degree}
            payload.pop('major_phase')
            payload.pop('stage')
            original = copy.deepcopy(payload)
            value = m.LunarPhaseModel.model_validate(payload)
            return {'result': value, 'input_unchanged': payload == original,
                    'degree_type': type(value.degrees_between_s_m).__name__}
        observe('lunar/legacy/' + repr(degree), legacy_lunar)
    for explicit in ({'major_phase': 'New Moon'}, {'stage': 'waxing'},
                     {'major_phase': None}, {'stage': None},
                     {'major_phase': 'New Moon', 'stage': 'waxing'}):
        payload = {key: value for key, value in lunar.items() if key not in ('major_phase', 'stage')}
        payload.update(explicit)
        observe('lunar/explicit/' + repr(explicit), lambda payload=payload: m.LunarPhaseModel.model_validate(payload))

    manual = subject()
    base = manual.model_dump(mode='python')
    for groups in ([], [[1, 2]], [[1]], [[2, 1]], [[0, 1]], [[1, 1]], [[1, 2], [2, 3]], [['1', '2']]):
        observe('cusps/groups/' + repr(groups), lambda groups=groups: m.AstrologicalBaseModel.model_validate(
            {**base, 'coincident_house_cusps': groups}))
    for representation in ('objects', 'dicts', 'numeric-strings', 'missing', 'bad-number'):
        def derived_cusps(representation=representation):
            payload = copy.deepcopy(base)
            payload['coincident_house_cusps'] = None
            fields = [name.lower() for name in manual.houses_names_list]
            for index, name in enumerate(fields):
                # Two explicitly supplied houses share a synthetic longitude.
                degree = 120.0 if index < 2 else float(index * 30)
                point = getattr(manual, name).model_copy(update={'abs_pos': degree})
                payload[name] = point if representation == 'objects' else point.model_dump(mode='python')
                if representation == 'numeric-strings':
                    payload[name]['abs_pos'] = str(degree)
            if representation == 'missing':
                payload.pop('third_house')
            if representation == 'bad-number':
                payload['third_house']['abs_pos'] = 'invalid degree'
            original_point = payload['first_house']
            value = m.AstrologicalBaseModel.model_validate(payload)
            return {'result': value, 'input_group_null': payload['coincident_house_cusps'] is None,
                    'same_point': value.first_house is original_point if representation == 'objects' else True}
        observe('cusps/derive/' + representation, derived_cusps)

    for changes in ({}, {'zodiac_type': 'Sidereal'},
                    {'zodiac_type': 'Sidereal', 'sidereal_mode': 'USER'},
                    {'custom_ayanamsa_t0': 2451545.0},
                    {'custom_ayanamsa_t0': 2451545.0, 'custom_ayanamsa_ayan_t0': 23.0}):
        observe('ayanamsa/' + repr(changes), lambda changes=changes: m.AstrologicalBaseModel.model_validate({**base, **changes}))
    for kind, anchor, frame in (('Midpoint', None, None), ('Midpoint', 'auto', 'anchored'),
                                ('Midpoint', 'auto', None), ('Davison', None, None), ('Davison', 'auto', 'anchored')):
        payload = {**base, 'first_subject': manual, 'second_subject': subject('Second'),
                   'composite_chart_type': kind, 'house_anchor': anchor, 'house_frame': frame}
        observe('composite/' + repr((kind, anchor, frame)), lambda payload=payload: m.CompositeSubjectModel.model_validate(payload))
    for values in ({}, {'cazimi_deg': 2.0, 'combust_deg': 1.0, 'under_beams_deg': 3.0},
                   {'cazimi_deg': 1.0, 'combust_deg': 1.0, 'under_beams_deg': 2.0}, {'cazimi_deg': 0.0}):
        observe('thresholds/' + repr(values), lambda values=values: m.SolarPhaseThresholdsModel(**values))
    for aspect, degrees in (('conjunction', 0.0), ('sextile', 60.0), ('square', 90.0),
                            ('trine', 120.0), ('opposition', 180.0), ('sextile', 61.0)):
        observe('voc/' + repr((aspect, degrees)), lambda aspect=aspect, degrees=degrees: m.VoidOfCourseAspectModel(
            planet='Venus', aspect=aspect, aspect_degrees=degrees, exact_time=datetime(2000, 1, 1, tzinfo=timezone.utc)))
    for value in (None, datetime(2000, 1, 1), datetime(2000, 1, 1, tzinfo=timezone.utc), '2000-01-01T12:00:00+02:00'):
        observe('sun-time/' + repr(value), lambda value=value: m.MoonPhaseSunInfoModel(sunrise=value))

    for model in (m.CompositeSubjectModel, m.PlanetReturnModel):
        for document in ({}, {'name': None, 'zodiac_type': 'invalid-zodiac'}, [], {'is_diurnal': 1.5}):
            observe('document/' + model.__name__ + '/' + repr(document),
                    lambda model=model, document=document: model.model_validate(document))

    for value in (manual, m.SolarPhaseThresholdsModel(), m.MoonPhaseSunInfoModel()):
        observe('identity/' + type(value).__name__,
                lambda value=value: type(value).model_validate(value) is value)

    def mutable_mapping():
        point = manual.sun.model_copy(deep=True)
        marker = object()
        name = point['name']
        point['speed'] = 1.25
        written, fields = point['speed'], sorted(point.model_fields_set)
        default_identity = point.get('not_a_field', marker) is marker
        del point['speed']
        absent = not hasattr(point, 'speed')
        point['speed'] = written
        return [name, written, fields, default_identity, absent, point]
    observe('dunder/mutable-public-fields', mutable_mapping)
    observe('dunder/missing-error', lambda: manual.sun['not_a_field'])
    return result


class S1ModelTests(unittest.TestCase):
    def test_public_models_match_source(self):
        differential(self, Path(__file__))


if __name__ == '__main__':
    if '--snapshot' in sys.argv:
        sys.path.insert(0, sys.argv[-1])
        print(json.dumps(snapshot(), ensure_ascii=True))
    else:
        unittest.main()
