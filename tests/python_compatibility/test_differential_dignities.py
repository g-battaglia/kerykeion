"""Public dignity tables and typed helpers against immutable Source 6.0.3."""
from __future__ import annotations

import contextlib
import copy
import inspect
import io
import json
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from installed_differential import differential

ROOT = Path(__file__).resolve().parents[2]


def canonical(value):
    if isinstance(value, dict):
        return ['dict', [[key, canonical(item)] for key, item in value.items()]]
    if isinstance(value, list):
        return ['list', [canonical(item) for item in value]]
    if isinstance(value, tuple):
        return ['tuple', [canonical(item) for item in value]]
    if isinstance(value, set):
        return ['set', sorted(value)]
    return [type(value).__name__, value]


def snapshot():
    from kerykeion import dignities
    from kerykeion.dignities import data, factory, rulers, triplicity_lords
    from tools.rust_core.differential import exception

    output = {}
    def observe(label, operation):
        try:
            output[label] = {'value': canonical(operation())}
        except Exception as error:
            output[label] = {'error': exception(error)}

    table_names = ('DOMICILE_RULERS', 'DETRIMENT_RULERS', 'EXALTATION_TABLE',
                   'FALL_TABLE', 'TRIPLICITY_RULERS', 'EGYPTIAN_TERMS',
                   'CHALDEAN_DECANS', 'DIGNITY_PLANETS')
    for name in table_names:
        output['table/' + name] = canonical(getattr(data, name))
    output['exports'] = dignities.__all__
    for name, function in (
        ('calculate_essential_dignity', factory.calculate_essential_dignity),
        ('get_domicile_ruler', rulers.get_domicile_ruler),
        ('get_exaltation_ruler', rulers.get_exaltation_ruler),
        ('get_triplicity_lords', triplicity_lords.get_triplicity_lords),
    ):
        output['declaration/' + name] = [str(inspect.signature(function)), inspect.getdoc(function),
                                          getattr(dignities, name) is function]

    signs = ['Ari', 'Tau', 'Gem', 'Can', 'Leo', 'Vir', 'Lib', 'Sco', 'Sag', 'Cap', 'Aqu', 'Pis']
    elements = ['Fire', 'Earth', 'Air', 'Water'] * 3
    positions = [-1e300, -1.0, -0.0, 0.0, 5.999, 6.0, 9.999, 10.0, 19.999,
                 20.0, 28.0, 29.999, 30.0, 1e300]
    for sign, element in zip(signs + ['Unknown'], elements + ['Unknown']):
        observe('domicile/' + sign, lambda sign=sign: rulers.get_domicile_ruler(sign))
        observe('exaltation/' + sign, lambda sign=sign: rulers.get_exaltation_ruler(sign))
        for planet in ('Sun', 'Moon', 'Mercury', 'Venus', 'Mars', 'Jupiter', 'Saturn', 'Uranus'):
            for position in positions:
                for diurnal in (True, False):
                    label = 'essential/' + repr((planet, sign, element, position, diurnal))
                    observe(label, lambda planet=planet, sign=sign, element=element, position=position, diurnal=diurnal:
                            factory.calculate_essential_dignity(planet, sign, element, position, diurnal))
    for element in elements[:4] + ['Unknown', '', None]:
        for diurnal in (True, False, 0, 1):
            def reading(element=element, diurnal=diurnal):
                model = triplicity_lords.get_triplicity_lords(element, diurnal)
                original = [model.__class__.__module__, model.__class__.__name__,
                            model.model_dump(), sorted(model.model_fields_set)]
                model.primary = 'Mars'
                return [original, model.model_dump(), sorted(model.model_fields_set)]
            observe('triplicity/' + repr((element, diurnal)), reading)

    # Public reference tables are mutable data. Both processes receive the same
    # ordinary edit before entry; no private helper or callback is replaced.
    saved = {name: copy.deepcopy(getattr(data, name)) for name in table_names}
    try:
        data.DOMICILE_RULERS['Ari'] = ['Mercury', 'Mars']
        data.DETRIMENT_RULERS['Ari'] = ['Mars']
        data.EXALTATION_TABLE['Ari'] = ('Mars', 12)
        data.FALL_TABLE['Ari'] = 'Jupiter'
        data.TRIPLICITY_RULERS['Fire']['day'] = 'Mars'
        data.EGYPTIAN_TERMS['Ari'] = [('Mars', 0, 10), ('Mercury', 10, 30)]
        data.CHALDEAN_DECANS['Ari'] = ['Jupiter', 'Mars', 'Venus']
        data.DIGNITY_PLANETS.add('Uranus')
        for diurnal in (True, False):
            for planet in ('Mars', 'Jupiter', 'Uranus'):
                for position in (9.999, 10.0, 20.0):
                    observe('edited/' + repr((diurnal, planet, position)),
                            lambda diurnal=diurnal, planet=planet, position=position:
                            factory.calculate_essential_dignity(planet, 'Ari', 'Fire', position, diurnal))
        observe('edited/domicile', lambda: rulers.get_domicile_ruler('Ari'))
        observe('edited/exaltation', lambda: rulers.get_exaltation_ruler('Ari'))
        observe('edited/triplicity', lambda: triplicity_lords.get_triplicity_lords('Fire', True).model_dump())
    finally:
        for name, original in saved.items():
            table = getattr(data, name)
            table.clear()
            table.update(original)
    return output


class DignitiesDifferential(unittest.TestCase):
    def test_public_dignities_match_reference(self):
        differential(self, Path(__file__))


if __name__ == "__main__":
    if len(sys.argv) > 1 and sys.argv[1] == "--snapshot":
        sys.path.insert(0, str(ROOT))
        library = Path(sys.argv[2]).resolve()
        sys.path.insert(0, str(library))
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            import kerykeion

            assert Path(kerykeion.__file__).resolve().is_relative_to(library)
            value = snapshot()
        print(json.dumps(value, ensure_ascii=False))
    else:
        unittest.main()
