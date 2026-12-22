"""Typed chart factories retain canonical models and public mutable data."""

import ast
import json
import subprocess
import unittest
from pathlib import Path

from compatibility_paths import SOURCE_REPOSITORY
from kerykeion import _native
from kerykeion.chart_data import factory
from kerykeion.schemas.models import AstrologicalSubjectModel


class NativeChartFactoryTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.source = subprocess.check_output([
            "git", "-C", SOURCE_REPOSITORY, "show",
            "f7608a1:kerykeion/chart_data/factory.py"], text=True)

    def compare(self, operation):
        # Only the public factory is called. The reference body is immutable;
        # no private helper/global mutation or observation timing is compared.
        namespace = {"__name__": factory.__name__}
        exec(compile(self.source, "pinned-chart-data-factory", "exec"), namespace)
        outputs = []
        for current in (namespace, {"ChartDataFactory": factory.ChartDataFactory}):
            try:
                value = operation(current, [])
                outputs.append((value, None))
            except Exception as error:
                outputs.append((None, (type(error).__name__, str(error))))
        self.assertEqual(outputs[0], outputs[1])

    def test_actual_child_orb_validation_errors_match_immutable_factory(self):
        root = Path(__file__).resolve().parents[2]
        fields = json.loads(
            (
                root / "validation/references/reference-chartdata/first_subject.json"
            ).read_text()
        )
        for options in (
            {"point_orb_adjustments": {"Sun": "wide"}},
            {"point_orb_adjustment_strategy": "widest"},
        ):
            self.compare(
                lambda ns, trace: ns["ChartDataFactory"].create_natal_chart_data(
                    AstrologicalSubjectModel.model_validate(fields), **options
                )
            )


    def test_valid_canonical_subject_is_not_executed_through_model_dump(self):
        root = Path(__file__).resolve().parents[2]
        fields = json.loads(
            (
                root / "validation/references/reference-chartdata/first_subject.json"
            ).read_text()
        )
        subject = AstrologicalSubjectModel.model_validate(fields)

        def reject_dump(*args, **kwargs):
            raise AssertionError("unexpected model_dump executor")

        object.__setattr__(subject, "model_dump", reject_dump)
        source = subprocess.check_output(
            [
                "git",
                "-C",
                SOURCE_REPOSITORY,
                "show",
                "f7608a1:kerykeion/chart_data/factory.py",
            ],
            text=True,
        )
        namespace = {"__name__": factory.__name__}
        exec(compile(source, "pinned-chart-data-factory", "exec"), namespace)
        expected = namespace["ChartDataFactory"].create_chart_data(
            "Natal", subject, active_points=[], active_aspects=[]
        )
        self.assertIs(expected.subject, subject)
        result = factory.ChartDataFactory.create_chart_data(
            "Natal", subject, active_points=[], active_aspects=[]
        )
        self.assertIs(result.subject, subject)
        self.assertEqual(result.chart_type, expected.chart_type)


    def test_current_canonical_subject_mutations_are_rebuilt_on_each_call(self):
        root = Path(__file__).resolve().parents[2]
        fields = json.loads(
            (
                root / "validation/references/reference-chartdata/first_subject.json"
            ).read_text()
        )
        subject = AstrologicalSubjectModel.model_validate(fields)
        one = factory.ChartDataFactory.create_natal_chart_data(
            subject, active_aspects=[]
        )
        subject.sun.abs_pos = subject.ascendant.abs_pos + 0.03125
        two = factory.ChartDataFactory.create_natal_chart_data(
            subject, active_aspects=[]
        )
        self.assertIs(one.subject, subject)
        self.assertIs(two.subject, subject)
        self.assertNotEqual(one.angularities, two.angularities)
        self.assertTrue(any(entry.distance == 0.0312 for entry in two.angularities))


    def test_composite_render_consumes_current_embedded_canonical_parents(self):
        from kerykeion.charts.drawer import ChartDrawer
        from kerykeion.schemas.models import CompositeSubjectModel

        root = Path(__file__).resolve().parents[2]
        path = (
            root
            / "validation/references/reference-composite-chartdata"
            / "midpoint_composite.json"
        )
        subject = CompositeSubjectModel.model_validate(json.loads(path.read_text()))
        result = factory.ChartDataFactory.create_composite_chart_data(
            subject, active_aspects=[]
        )
        self.assertIs(result.subject, subject)
        drawer = ChartDrawer(result)
        self.assertIn("ChartA and ChartB", drawer.generate_svg_string())
        subject.first_subject.name = "MutableParent"
        self.assertIn("MutableParent", drawer.generate_svg_string())


    def test_public_return_first_charts_keep_optional_metadata_and_live_models(self):
        """Manual Return subjects retain their class, references and absent metadata."""
        from kerykeion.schemas.models import (
            DualChartDataModel,
            PlanetReturnModel,
            SingleChartDataModel,
        )
        from kerykeion.utilities.core import get_kerykeion_point_from_degree

        house_names = [
            "First_House", "Second_House", "Third_House", "Fourth_House",
            "Fifth_House", "Sixth_House", "Seventh_House", "Eighth_House",
            "Ninth_House", "Tenth_House", "Eleventh_House", "Twelfth_House",
        ]

        def manual_fields(name):
            return {
                "name": name,
                "zodiac_type": "Tropical",
                "houses_system_identifier": "P",
                "houses_system_name": "Manual cusps",
                "perspective_type": "Apparent Geocentric",
                "houses_names_list": house_names.copy(),
                "active_points": ["Sun", "Moon"],
                "sun": get_kerykeion_point_from_degree(
                    15.0, "Sun", "AstrologicalPoint"
                ),
                "moon": get_kerykeion_point_from_degree(
                    75.0, "Moon", "AstrologicalPoint"
                ),
                **{
                    house.lower(): get_kerykeion_point_from_degree(
                        index * 30.0, house, "House"
                    )
                    for index, house in enumerate(house_names)
                },
            }

        first = PlanetReturnModel(
            **manual_fields("Manual solar return"), return_type="Solar"
        )
        second = PlanetReturnModel(
            **manual_fields("Manual lunar return"), return_type="Lunar"
        )
        dated = AstrologicalSubjectModel(
            **manual_fields("Manual dated subject"),
            city="Owned", nation="XX", lng=0.0, lat=0.0, tz_str="UTC",
            iso_formatted_local_datetime="2000-01-01T00:00:00+00:00",
            iso_formatted_utc_datetime="2000-01-01T00:00:00+00:00",
            julian_day=2451544.5, day_of_week="Saturday",
            year=2000, month=1, day=1, hour=0, minute=0, is_diurnal=True,
        )
        optional_metadata = (
            "city", "nation", "lng", "lat", "tz_str",
            "iso_formatted_local_datetime", "iso_formatted_utc_datetime",
            "julian_day", "day_of_week",
        )
        civil_fields = ("year", "month", "day", "hour", "minute")

        def assert_return(subject):
            self.assertIs(type(subject), PlanetReturnModel)
            for field in optional_metadata:
                self.assertIsNone(getattr(subject, field), field)
            for field in civil_fields:
                self.assertNotIn(field, type(subject).model_fields)
                self.assertFalse(hasattr(subject, field), field)

        def reject_dump(*args, **kwargs):
            raise AssertionError("unexpected model_dump executor")

        for subject in (first, second, dated):
            object.__setattr__(subject, "model_dump", reject_dump)
        assert_return(first)
        assert_return(second)
        for other in (dated, second):
            with self.subTest(second_class=type(other).__name__):
                result = factory.ChartDataFactory.create_chart_data(
                    "Transit", first, other,
                    active_points=["Sun", "Moon"], active_aspects=[],
                    include_house_comparison=True,
                )
                self.assertIs(type(result), DualChartDataModel)
                self.assertEqual(result.chart_type, "Transit")
                self.assertIs(result.first_subject, first)
                self.assertIs(result.second_subject, other)
                self.assertIsNone(result.house_comparison)
                assert_return(result.first_subject)
                if other is second:
                    assert_return(result.second_subject)
                else:
                    self.assertIs(type(result.second_subject), AstrologicalSubjectModel)
                    self.assertEqual(result.second_subject.year, 2000)
        single = factory.ChartDataFactory.create_chart_data(
            "SingleReturnChart", first,
            active_points=["Sun", "Moon"], active_aspects=[],
        )
        self.assertIs(type(single), SingleChartDataModel)
        self.assertEqual(single.chart_type, "SingleReturnChart")
        self.assertIs(single.subject, first)
        assert_return(single.subject)


    def test_public_factory_declarations_and_typed_delegates(self):
        source = subprocess.check_output([
            "git", "-C", SOURCE_REPOSITORY, "show",
            "f7608a1:kerykeion/chart_data/factory.py"], text=True)
        old = next(n for n in ast.parse(source).body if isinstance(n, ast.ClassDef)
                   and n.name == "ChartDataFactory")
        new = next(n for n in ast.parse(Path(factory.__file__).read_text()).body
                   if isinstance(n, ast.ClassDef) and n.name == "ChartDataFactory")
        self.assertEqual(ast.get_docstring(old), ast.get_docstring(new))
        old_methods = {n.name: n for n in old.body if isinstance(n, ast.FunctionDef)
                       and not n.name.startswith("_")}
        new_methods = {n.name: n for n in new.body if isinstance(n, ast.FunctionDef)}
        self.assertEqual(list(old_methods), list(new_methods))
        for name, original in old_methods.items():
            current = new_methods[name]
            with self.subTest(method=name):
                expected_doc = ast.get_docstring(original)
                # The owner-authorized version selector is the only addition
                # to the immutable v6 declaration. Keep the rest source-exact.
                if name in {"create_chart_data", "create_synastry_chart_data"}:
                    original.args.kwonlyargs.append(ast.arg(arg="score_version", annotation=ast.Name(id="str", ctx=ast.Load())))
                    original.args.kw_defaults.append(ast.Constant(value="v2"))
                    expected_doc = expected_doc.replace("Args:\n", 'Args:\n    score_version: "v2" (default) or explicit legacy "v1" for a requested\n        relationship score. V2 requires the five Tropical/Apparent\n        Geocentric points; disabling score inclusion skips scoring.\n', 1)
                    if name == "create_synastry_chart_data":
                        expected_doc = expected_doc.replace("aspects and the relationship score. ``None`` (default) disables it.", "aspects and the V1 relationship score. V2 uses its fixed profile.\n        ``None`` (default) disables it.")
                self.assertEqual(ast.dump(original.args), ast.dump(current.args))
                self.assertEqual(ast.dump(original.returns), ast.dump(current.returns))
                self.assertEqual(expected_doc, ast.get_docstring(current))
                self.assertEqual(len(current.body), 2)
                self.assertIsInstance(current.body[1], ast.Return)
                self.assertIsInstance(current.body[1].value, ast.Call)
                self.assertEqual(current.body[1].value.func.value.id, "_native")
        self.assertEqual(factory.ANGULARITY_ORB_DEGREES, 8.0)
        self.assertEqual(factory.STELLIUM_MIN_POINTS, 3)
        from kerykeion import ChartDataFactory
        self.assertIs(ChartDataFactory, factory.ChartDataFactory)

    def test_subject_input_does_not_execute_model_dump(self):
        from tests.python_compatibility.installed_charts_support import subject
        value = subject()
        def reject(*args, **kwargs):
            raise AssertionError("unexpected model_dump executor")
        object.__setattr__(value, "model_dump", reject)
        result = factory.ChartDataFactory.create_natal_chart_data(value,
            active_points=[], active_aspects=[])
        self.assertIs(result.subject, value)
        self.assertEqual(result.chart_type, "Natal")


if __name__ == "__main__":
    unittest.main()
