"""Public zodiacal releasing, mutable tables, anchors and aliases versus Source."""
from __future__ import annotations
import contextlib
import io
import json
import os
from pathlib import Path
import sys
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from failures import qualified_exception_class
from compatibility_paths import real_backend, EPHE_DIR, SOURCE_PYTHON, SOURCE_REPOSITORY, SOURCE_ROOT

from installed_differential import installed_observations

ROOT = Path(__file__).resolve().parents[2]


def snapshot():
    from kerykeion.zodiacal_releasing import factory
    from kerykeion.schemas.models import AstrologicalSubjectModel, PlanetReturnModel, CompositeSubjectModel
    fields = json.loads((ROOT / 'validation/references/reference-chartdata/first_subject.json').read_text())
    groups = {name: {} for name in ('timeline', 'lots', 'anchors', 'settings', 'errors', 'identity')}
    def subject(**updates):
        model = AstrologicalSubjectModel.model_validate(fields)
        for name, value in updates.items(): setattr(model, name, value)
        return model
    def canonical(value):
        if hasattr(type(value), 'model_fields'):
            return {'type': type(value).__module__ + '.' + type(value).__name__,
                    'fields': {name: canonical(getattr(value, name)) for name in type(value).model_fields},
                    'fields_set': sorted(value.model_fields_set)}
        if isinstance(value, (list, tuple)): return [canonical(item) for item in value]
        if isinstance(value, dict): return {key: canonical(item) for key, item in value.items()}
        return value
    def observe(group, label, call):
        try: result = {'value': canonical(call())}
        except Exception as error:
            result = {'error': qualified_exception_class(type(error))}
        groups[group][label] = result
    def release(model=None, **options):
        return factory.ZodiacalReleasingFactory.from_subject(subject() if model is None else model, **options)
    for levels in (0, 1, 2, 3, 4, 9):
        for target in (None, '2026-06-04', '2026-06-04T12:00:00.123456'):
            observe('timeline', f'{levels}/{target}', lambda levels=levels, target=target: release(levels=levels, target_date=target, life_cap_years=50))
    for cap in (-1, 0, 1, 100, 250):
        observe('timeline', 'cap/' + str(cap), lambda cap=cap: release(levels=1, life_cap_years=cap))
    for lot in ('fortune', 'spirit'):
        for sect in (True, False):
            observe('lots', f'{lot}/{sect}', lambda lot=lot, sect=sect: release(subject(is_diurnal=sect), lot=lot, levels=1))
    def stored_lot():
        model = subject(); model.pars_fortunae = model.sun.model_copy(update={'name': 'Pars_Fortunae', 'abs_pos': 450.})
        return release(model, levels=1), release(model, lot='spirit', levels=1)
    observe('lots', 'stored-fortune', stored_lot)
    for name in ('ascendant', 'sun', 'moon'):
        observe('errors', 'missing/' + name, lambda name=name: release(subject(**{name: None})))
    for target in ('1990-06-15', '1990-06-15T14:30:00', '1980-01-01', '2150-01-01', '20260101', '2026W011'):
        observe('anchors', target, lambda target=target: release(levels=4, target_date=target, life_cap_years=1))
    def iso_only(kind, local):
        data = dict(fields, iso_formatted_local_datetime=local, return_type='Solar')
        if kind == 'return': model = PlanetReturnModel.model_validate(data)
        else:
            data.update(first_subject=subject(), second_subject=subject(), composite_chart_type=kind)
            model = CompositeSubjectModel.model_validate(data)
        return release(model, levels=3, target_date='2026-06-04')
    for kind in ('return', 'Davison'):
        for local in ('1990-06-15T14:30:17+02:00', '1990-06-15T14:30:17.123456+02:00'):
            observe('anchors', kind + '/' + local, lambda kind=kind, local=local: iso_only(kind, local))
    def no_anchor():
        data = dict(fields, first_subject=subject(), second_subject=subject(), composite_chart_type='Midpoint', iso_formatted_local_datetime=None, iso_formatted_utc_datetime=None, julian_day=None)
        return release(CompositeSubjectModel.model_validate(data))
    observe('errors', 'midpoint-no-anchor', no_anchor)
    for options in ({'lot': "wrong'lot"}, {'target_date': 'bad-date'}, {'target_date': '2026-02-30'}, {'target_date': '2026-06-04T00:00:00Z'}, {'target_date': '-0050-01-01'}):
        observe('errors', repr(options), lambda options=options: release(**options))
    for updates in ({'year': 0}, {'month': 13}, {'day': 0}):
        observe('errors', repr(updates), lambda updates=updates: release(subject(**updates)))
    def public_settings(years=None, rulers=None, tropical=None, signs=None):
        with contextlib.ExitStack() as cleanup:
            for name, value in [('GENERAL_YEARS', years), ('TRADITIONAL_RULERS', rulers), ('TROPICAL_YEAR_DAYS', tropical), ('SIGN_CODES', signs)]:
                if value is not None: cleanup.enter_context(patch.object(factory, name, value))
            return release(levels=3, target_date='2026-06-04', life_cap_years=50)
    observe('settings', 'years', lambda: public_settings(years=dict(factory.GENERAL_YEARS, Ari=4, Can=8, Lib=11, Cap=12)))
    observe('settings', 'rulers', lambda: public_settings(rulers={sign: 'Owned ' + sign for sign in factory.TRADITIONAL_RULERS}))
    observe('settings', 'tropical', lambda: public_settings(tropical=360.))
    observe('settings', 'signs', lambda: public_settings(signs=list(reversed(factory.SIGN_CODES))))
    def identity():
        original = subject(); before = canonical(original)
        model = release(original, levels=4, target_date='2026-06-04')
        rows, aliases = model.periods, []
        for selected in model.current_path:
            aliases.append(any(selected is row for row in rows)); rows = selected.subperiods
        model.current_path[-1].ruler = 'Changed selected ruler'
        return aliases, before == canonical(original), model.periods, model.current_path
    observe('identity', 'current-path-aliases', identity)
    return groups


class ZodiacalReleasingDifferential(unittest.TestCase):
    def observations(self):
        file = Path(__file__).resolve()
        environment = dict(KERYKEION_BACKEND=real_backend(), KERYKEION_EPHE_PATH=EPHE_DIR,
                           SWISSEPH_EPHE_DIR=EPHE_DIR)
        with patch.dict(os.environ, environment):
            installed = installed_observations(self, file)
        if installed is not None:
            return installed

        sys.path.insert(0, str(ROOT))
        from tools.rust_core.differential import run_children, verify_source

        commands = {
            "source": [str(SOURCE_PYTHON), "-I", "-B", str(file), "--snapshot", str(SOURCE_ROOT)],
            "candidate": [sys.executable, "-I", "-B", str(file), "--snapshot"],
        }
        verify_source(SOURCE_ROOT, SOURCE_REPOSITORY)
        observations = run_children(commands, dict(os.environ, **environment), parallel=False)
        verify_source(SOURCE_ROOT, SOURCE_REPOSITORY)
        return json.loads(observations["source"]), json.loads(observations["candidate"])

    def compare(self, group):
        cls = type(self)
        if "source" not in vars(cls):
            cls.source, cls.candidate = self.observations()
        self.assertEqual(set(self.source[group]), set(self.candidate[group]))
        for case, value in self.source[group].items():
            with self.subTest(case=case):
                actual = self.candidate[group][case]
                self.assertTrue(actual == value, f'Public releasing mismatch: {group}/{case}')
    def test_recursive_timeline_and_limits(self): self.compare('timeline')
    def test_lots_and_sect(self): self.compare('lots')
    def test_split_iso_and_boundary_anchors(self): self.compare('anchors')
    def test_public_mutable_tables(self): self.compare('settings')
    def test_kerykeion_errors_and_causes(self): self.compare('errors')
    def test_current_path_aliases_and_mutations(self): self.compare('identity')


if __name__ == '__main__':
    if len(sys.argv) > 1 and sys.argv[1] == '--snapshot':
        library = Path(sys.argv[2]).resolve() if len(sys.argv) > 2 else ROOT / "python"
        sys.path.insert(0, str(library))
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            import kerykeion

            assert Path(kerykeion.__file__).resolve().is_relative_to(library)
            result = snapshot()
        print(json.dumps(result, ensure_ascii=False))
    else:
        unittest.main()
