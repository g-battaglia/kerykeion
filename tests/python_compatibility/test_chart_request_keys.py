"""Check the common chart request and public dispatch for every chart kind."""

import inspect
import unittest

from installed_charts_support import chart_kind, subject
from kerykeion import ChartDataFactory, _native
from kerykeion.charts.utils import DEFAULT_WEIGHTED_POINT_WEIGHTS
from kerykeion.schemas import KerykeionException


class ChartRequestTests(unittest.TestCase):
    def requests(self):
        """Use the public defaults and manual geometry, not an ephemeris."""
        first, second = subject(), subject("Second")
        # The fixture has this angle but does not track it. V2 requires both.
        for owner in (first, second):
            owner.active_points.append("Ascendant")
        composite = chart_kind("Composite").subject
        returning = chart_kind("SingleReturnChart").subject
        factory = ChartDataFactory
        for kind, method, args in (
            ("Natal", factory.create_natal_chart_data, (first,)),
            ("Synastry", factory.create_synastry_chart_data, (first, second)),
            ("Transit", factory.create_transit_chart_data, (first, second)),
            ("Composite", factory.create_composite_chart_data, (composite,)),
            ("DualReturnChart", factory.create_return_chart_data, (first, returning)),
            ("SingleReturnChart", factory.create_single_wheel_return_chart_data, (returning,)),
            ("Progression", factory.create_progression_chart_data, (first, second)),
        ):
            options = dict(axis_orb_limit=None, point_orb_adjustments={})
            if len(args) == 2:
                options["include_house_comparison"] = False
            bound = inspect.signature(factory.create_chart_data).bind(
                kind, *args, include_relationship_score=kind == "Synastry", **options
            )
            bound.apply_defaults()
            # V2 must not try to decode the V1-only settings.
            values = dict(
                bound.arguments,
                default_distribution_weights=DEFAULT_WEIGHTED_POINT_WEIGHTS,
                score_active=None,
                score_settings_input=None,
            )
            yield method, args, options, bound.arguments, values

    def test_convenience_and_generic_requests_agree_with_the_native_default(self):
        for method, args, options, generic, values in self.requests():
            with self.subTest(method=method.__name__):
                expected = method(*args, **options).model_dump_json()
                self.assertEqual(ChartDataFactory.create_chart_data(**generic).model_dump_json(), expected)
                self.assertEqual(_native.chart_factory_create(**values).model_dump_json(), expected)
                del values["score_version"]
                self.assertEqual(_native.chart_factory_create(**values).model_dump_json(), expected)

    def test_required_nulls_unknown_keys_and_bad_types(self):
        for method, _, _, _, values in self.requests():
            for key in values:
                if key == "score_version":
                    continue
                with self.subTest(method=method.__name__, key=key):
                    incomplete = values.copy()
                    del incomplete[key]
                    with self.assertRaisesRegex(TypeError, f'Missing required keyword "{key}"'):
                        _native.chart_factory_create(**incomplete)
            with self.subTest(method=method.__name__):
                with self.assertRaisesRegex(TypeError, 'Unexpected keyword "invalid"'):
                    _native.chart_factory_create(**values, invalid=True)
                with self.assertRaises(TypeError):
                    _native.chart_factory_create(**dict(values, active_points=42))
                with self.assertRaisesRegex(KerykeionException, "axis_orb_limit must be a positive number"):
                    _native.chart_factory_create(**dict(values, axis_orb_limit=0.0))
