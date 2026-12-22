"""Typed dominant delegates and the documented strategy extension boundary."""
import json
from pathlib import Path
import unittest
from unittest.mock import patch
from kerykeion import _native, DominantsFactory
from kerykeion.dominants.base import BaseDominantStrategy, Category, DominantsConfig
from kerykeion.dominants.strategies import ModernDominantStrategy, ElementalBalanceStrategy, AlmutenFigurisStrategy
from kerykeion.schemas.models import AstrologicalSubjectModel, DominantsModel


class NativeDominantsFactoryTests(unittest.TestCase):
    def subject(self):
        return AstrologicalSubjectModel.model_validate(json.loads((Path(__file__).resolve().parents[2] /
            "validation/references/reference-chartdata/first_subject.json").read_text()))

    def test_public_subject_and_birth_delegates_are_required(self):
        marker = RuntimeError("owned native delegate")
        for name, invoke in (("dominants_from_subject", lambda: DominantsFactory.from_subject(self.subject())),
                             ("dominants_from_birth_data", lambda: DominantsFactory.from_birth_data("Owned", 1990, 1, 1))):
            with self.subTest(name=name), patch.object(_native, name, side_effect=marker):
                with self.assertRaises(RuntimeError) as caught: invoke()
                self.assertIs(caught.exception, marker)

    def test_all_builtin_public_computes_use_the_typed_entry(self):
        marker = RuntimeError("owned strategy delegate")
        for strategy in (ModernDominantStrategy(), ElementalBalanceStrategy(), AlmutenFigurisStrategy()):
            with self.subTest(strategy=strategy.name), patch.object(_native, "dominants_strategy_compute", side_effect=marker):
                with self.assertRaises(RuntimeError) as caught: strategy.compute(self.subject(), DominantsConfig())
                self.assertIs(caught.exception, marker)

    def test_custom_strategy_gets_original_subject_and_canonical_config(self):
        subject = self.subject()
        observed = []
        class Custom(BaseDominantStrategy):
            name = "custom-owned"
            def compute(self, value, config):
                observed.append((value is subject, type(config), config.active_points, config.custom_weights))
                return self.build_model(categories={"planets": Category(scores={"Sun": 1.0}, dominant={"Sun"})})
        result = DominantsFactory.from_subject(subject, strategy=Custom(), active_points=["Sun"], custom_weights={"sun": 4.0})
        self.assertEqual(observed, [(True, DominantsConfig, ["Sun"], {"sun": 4.0})])
        self.assertIs(type(result), DominantsModel)
        self.assertEqual(result.strategy_name, "custom-owned")
        self.assertEqual(result.dominant_planet, "Sun")

    def test_custom_callback_error_identity_is_retained(self):
        marker = ValueError("owned callback")
        class Custom:
            name = "custom-owned"
            def compute(self, value, config): raise marker
        with self.assertRaises(ValueError) as caught:
            DominantsFactory.from_subject(self.subject(), strategy=Custom())
        self.assertIs(caught.exception, marker)

    def test_builtin_calculation_never_calls_python_model_dump(self):
        with patch.object(AstrologicalSubjectModel, "model_dump", side_effect=AssertionError("serializer")):
            result = DominantsFactory.from_subject(self.subject(), strategy="modern")
        self.assertIs(type(result), DominantsModel)
        self.assertTrue(result.planets)


if __name__ == "__main__": unittest.main()
