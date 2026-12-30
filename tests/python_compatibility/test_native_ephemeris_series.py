"""Public series routes, mutable inputs and canonical result construction."""
import ast
from datetime import datetime, timedelta
from pathlib import Path
import subprocess
import sys
import unittest
from unittest.mock import patch

from compatibility_paths import SOURCE_REPOSITORY, select_real_backend

from kerykeion import _native
from kerykeion.ephemeris_backend import backend
from kerykeion.ephemeris_data.factory import EphemerisDataFactory as Factory
from kerykeion.schemas import EphemerisDictModel
from kerykeion.schemas.models import AstrologicalSubjectModel, KerykeionPointModel
from kerykeion.schemas.exceptions import KerykeionException

sys.path.insert(0, str(Path(__file__).resolve().parent))
from test_differential_ephemeris_data import SeriesEphe, series_provider

ROOT = Path(__file__).resolve().parents[2]
PIN = '6ed3438f9ac9bb5b3bef1d3e1386923b3caef292'
PATH = 'python/kerykeion/ephemeris_data/factory.py'


class NativeEphemerisSeries(unittest.TestCase):
    def setUp(self):
        select_real_backend(backend.ephe)

    def tearDown(self):
        select_real_backend(backend.ephe)

    def make(self, **kwargs):
        return Factory(datetime(2000, 1, 1), datetime(2000, 1, 3),
                       active_points=['Sun', 'Moon'], **kwargs)

    def test_public_lifecycle_delegates_to_typed_native_entries(self):
        value = self.make()
        date = datetime(2000, 1, 1)
        for native, invoke in (
            ('ephemeris_series_initialize', lambda: Factory(date, date)),
            ('ephemeris_series_data', lambda: value.get_ephemeris_data()),
            ('ephemeris_series_iter', lambda: value.iter_ephemeris_data()),
            ('ephemeris_series_subjects', lambda: value.get_ephemeris_data_as_astrological_subjects()),
        ):
            error = RuntimeError('typed series entry required')
            with self.subTest(native=native), patch.object(_native, native, side_effect=error):
                with self.assertRaises(RuntimeError) as raised:
                    invoke()
                self.assertIs(raised.exception, error)

    def test_grid_counts_caps_and_caller_selections(self):
        start = datetime(2026, 6, 4)
        for kind, span in (('days', timedelta(days=2)), ('hours', timedelta(hours=2)),
                           ('minutes', timedelta(minutes=2))):
            points, stars = ['Sun', 'Moon'], ['Spica']
            value = Factory(start, start + span, step_type=kind,
                            active_points=points, active_fixed_stars=stars)
            self.assertEqual(len(value.dates_list), 3)
            self.assertEqual(value.dates_list[0].isoformat(), '2026-06-04T00:00:00+00:00')
            self.assertIsNot(value.active_points, points)
            self.assertIsNot(value.active_fixed_stars, stars)
            points.append('Mercury')
            stars.clear()
            self.assertEqual(value.active_points, ['Sun', 'Moon'])
            self.assertEqual(value.active_fixed_stars, ['Spica'])
        with self.assertRaisesRegex(ValueError, 'Too many days: 3 > 1'):
            self.make(max_days=1)
        self.assertEqual(len(self.make(max_days=0).dates_list), 3)
        for step in (0, -1):
            with self.assertRaisesRegex(ValueError, 'step must be a positive integer'):
                self.make(step=step)

    def test_large_grid_keeps_public_root_warning(self):
        with self.assertLogs(level='WARNING') as captured:
            value = Factory(datetime(2020, 1, 1), datetime(2020, 1, 1) + timedelta(days=1000),
                            max_days=None)
        self.assertEqual(len(value.dates_list), 1001)
        self.assertEqual(captured.output, [
            'WARNING:root:Large number of dates: 1001. The calculation may take a while.'])

    def test_samples_and_subjects_use_canonical_mutable_models(self):
        with series_provider(SeriesEphe()):
            value = self.make()
            samples = value.get_ephemeris_data()
            models = value.get_ephemeris_data(True)
            subjects = value.get_ephemeris_data_as_astrological_subjects()
            ignored = value.get_ephemeris_data_as_astrological_subjects(True)
        self.assertEqual(len(samples), 3)
        self.assertEqual(subjects, ignored)
        self.assertTrue(all(type(subject) is AstrologicalSubjectModel for subject in subjects))
        for raw, model, subject in zip(samples, models, subjects):
            self.assertIs(type(model), EphemerisDictModel)
            self.assertEqual(set(raw), {'date', 'planets', 'houses', 'ephemeris_warnings',
                                        'polar_house_fallbacks'})
            self.assertEqual(model.model_fields_set, set(raw))
            self.assertEqual(model.fixed_stars, [])
            self.assertEqual([point.name for point in raw['planets']], ['Sun', 'Moon'])
            self.assertEqual(len(raw['houses']), 12)
            self.assertTrue(all(type(point) is KerykeionPointModel
                                for point in raw['planets'] + raw['houses']))
            self.assertEqual(raw['planets'][0], subject.sun)
            self.assertEqual(model.planets, raw['planets'])
            self.assertEqual(model.date, raw['date'])
            self.assertEqual(raw['ephemeris_warnings'], subject.ephemeris_warnings)
            self.assertEqual(raw['polar_house_fallbacks'], subject.polar_house_fallbacks)
        models[0].date = 'mutable'
        self.assertEqual(models[0].date, 'mutable')
        subjects[0].name = 'mutable'
        self.assertEqual(subjects[0].name, 'mutable')

    def test_iterator_is_lazy_and_can_release_after_one_sample(self):
        entered = []

        class Dates(list):
            def __iter__(self):
                entered.append("dates")
                yield from super().__iter__()

        with series_provider(SeriesEphe()):
            factory = self.make()
            expected = factory.get_ephemeris_data(as_model=True)
            factory.dates_list = Dates(factory.dates_list)
            samples = factory.iter_ephemeris_data(as_model=True)
            self.assertIs(iter(samples), samples)
            self.assertEqual(entered, [])
            self.assertEqual(next(samples), expected[0])
            self.assertEqual(entered, ["dates"])
            with backend.ephemeris_session():
                pass
            samples.close()
            with self.assertRaises(StopIteration):
                next(samples)

    def test_iterator_preserves_sample_order_and_closes_on_cancellation(self):
        with series_provider(SeriesEphe()):
            factory = self.make()
            self.assertEqual(list(factory.iter_ephemeris_data()), factory.get_ephemeris_data())
            samples = factory.iter_ephemeris_data()
            next(samples)
            refusal = KeyboardInterrupt("series sample cancelled")
            with patch.object(backend.ephe, "calc_ut", side_effect=refusal):
                with self.assertRaises(KeyboardInterrupt) as raised:
                    next(samples)
            self.assertIs(raised.exception, refusal)
            with self.assertRaises(StopIteration):
                next(samples)

    def test_iterator_reads_current_point_selection_for_each_sample(self):
        with series_provider(SeriesEphe()):
            factory = self.make()
            samples = factory.iter_ephemeris_data()
            factory.active_points = ['Sun']
            self.assertEqual([point.name for point in next(samples)['planets']], ['Sun'])
            factory.active_points[:] = ['Moon']
            self.assertEqual([point.name for point in next(samples)['planets']], ['Moon'])
            factory.active_points = ['Sun', 'Moon']
            self.assertEqual([point.name for point in next(samples)['planets']], ['Sun', 'Moon'])
            with self.assertRaises(StopIteration):
                next(samples)

    def test_callback_failure_is_not_suppressed_and_empty_series_needs_no_calculation(self):
        error = KeyboardInterrupt('series cancelled')
        with series_provider(SeriesEphe()), patch.object(backend.ephe, 'calc_ut', side_effect=error):
            with self.assertRaises(KeyboardInterrupt) as raised:
                self.make().get_ephemeris_data()
            self.assertIs(raised.exception, error)
        with series_provider(SeriesEphe(fail=True)):
            with self.assertRaises(KerykeionException):
                self.make().get_ephemeris_data()
        with series_provider(SeriesEphe()):
            self.assertEqual(len(self.make().get_ephemeris_data()), 3)
        empty = self.make()
        empty.dates_list = []
        empty.tz_str = 'bad/zone'
        with patch.object(backend.ephe, 'calc_ut', side_effect=AssertionError('empty series calculated')):
            self.assertEqual(empty.get_ephemeris_data(), [])
            self.assertEqual(empty.get_ephemeris_data_as_astrological_subjects(), [])

    def test_projection_failure_waits_for_every_calculation(self):
        """A provider refusal in a later sample still precedes a model failure in the first."""
        projection = ValueError('sample model refused')
        for model, name in ((KerykeionPointModel, 'get_ephemeris_data'),
                            (AstrologicalSubjectModel, 'get_ephemeris_data_as_astrological_subjects')):
            with self.subTest(route=name), series_provider(SeriesEphe()):
                original = backend.ephe.calc_ut
                counts = []

                def calculate(*args, **kwargs):
                    counts[-1] += 1
                    return original(*args, **kwargs)

                with patch.object(backend.ephe, 'calc_ut', side_effect=calculate):
                    counts.append(0)
                    getattr(self.make(), name)()
                    with patch.object(model, 'model_validate', side_effect=projection):
                        counts.append(0)
                        with self.assertRaises(ValueError) as raised:
                            getattr(self.make(), name)()
                self.assertIs(raised.exception, projection)
                self.assertGreater(counts[0], 0)
                self.assertEqual(counts[0], counts[1])

    def test_public_signatures_and_docstrings_match_source(self):
        source = ast.parse(subprocess.check_output([
            'git', '-C', SOURCE_REPOSITORY, 'show',
            PIN + ':kerykeion/ephemeris_data/factory.py'], text=True))
        current = ast.parse((ROOT / PATH).read_text())
        def public(tree):
            cls = next(node for node in tree.body if isinstance(node, ast.ClassDef)
                       and node.name == 'EphemerisDataFactory')
            return cls, {node.name: node for node in cls.body if isinstance(node, ast.FunctionDef)
                         and (not node.name.startswith('_') or node.name == '__init__')}
        from documentation_additions_support import reference_docstring
        expected_class, expected = public(source)
        actual_class, actual = public(current)
        self.assertEqual(ast.get_docstring(expected_class, clean=False),
                         ast.get_docstring(actual_class, clean=False))
        self.assertEqual(set(expected), set(actual))
        constants = {'_MAX_DAYS': 730, '_MAX_HOURS': 8760, '_MAX_MINUTES': 525600}
        class Defaults(ast.NodeTransformer):
            def visit_Name(self, node):
                return ast.Constant(constants[node.id]) if node.id in constants else node
        for name in expected:
            self.assertEqual(ast.dump(Defaults().visit(expected[name].args)), ast.dump(actual[name].args))
            reference_return = expected[name].returns
            if name == "iter_ephemeris_data":
                self.assertEqual(ast.unparse(reference_return),
                                 "Generator[dict[str, Any] | EphemerisDictModel, None, None]")
                reference_return = ast.parse(
                    "Iterator[dict[str, Any] | EphemerisDictModel]", mode="eval",
                ).body
            self.assertEqual(ast.dump(reference_return) if reference_return else None,
                             ast.dump(actual[name].returns) if actual[name].returns else None)
            self.assertEqual(ast.get_docstring(expected[name], clean=False),
                             reference_docstring("python/kerykeion/ephemeris_data/factory.py",
                                 "EphemerisDataFactory." + name,
                                 ast.get_docstring(actual[name], clean=False)))


if __name__ == '__main__':
    unittest.main()
