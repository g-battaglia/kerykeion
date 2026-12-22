"""Public element and quality distributions over fixed subject data."""

import json
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from failures import expect_public_failure, qualified_exception_class
from installed_charts_support import subject
from installed_differential import differential


def snapshot():
    from kerykeion.charts import utils

    first, second = subject(), subject("Second subject")
    spica = first.moon.model_copy(update={"name": "Spica"})
    first.fixed_stars = [spica]
    points = ["SUN", "Moon", "Sun", "Missing", "Mars"]
    outputs = {}

    def observe(label, calculate, names, subjects, **options):
        try:
            totals = calculate([], names, *subjects, **options)
        except Exception as error:
            outcome = {"error": qualified_exception_class(type(error))}
        else:
            outcome = {"values": [(key, type(value).__name__, value.hex() if type(value) is float else value)
                                  for key, value in totals.items()]}
        outputs[label] = outcome

    for calculate in (utils.calculate_element_points, utils.calculate_quality_points):
        prefix = calculate.__name__
        for method in ("weighted", "pure_count", "unknown", None):
            for weights in (None, {}, {"SUN": 2.5, "__DEFAULT__": 3.0, "Spica": -0.0},
                            {"Sun": float("nan"), "Moon": float("inf")}, {"Sun": None}):
                observe(f"{prefix}/{method}/{weights!r}", calculate, points, (first,),
                        method=method, custom_weights=weights, include_fixed_stars=True)
        observe(f"{prefix}/empty", calculate, [], (first,))

    for calculate in (utils.calculate_synastry_element_points, utils.calculate_synastry_quality_points):
        prefix = calculate.__name__
        for as_percentages in (True, False):
            for weight in (0.0, -0.0, 2.5, -2.0, float("nan"), float("inf")):
                observe(f"{prefix}/{as_percentages}/{weight!r}", calculate, ["Sun", "Sun"],
                        (first, second), custom_weights={"sun": weight}, as_percentages=as_percentages)
            observe(f"{prefix}/{as_percentages}/empty", calculate, [], (first, second),
                    as_percentages=as_percentages)
    return outputs


class PublicChartDistributionTests(unittest.TestCase):
    def test_public_distribution_values_and_errors_match_source(self):
        differential(self, Path(__file__))

    def test_string_weight_is_rejected_by_the_typed_facade(self):
        from kerykeion.charts import utils

        model = subject()
        for calculate in (utils.calculate_element_points, utils.calculate_quality_points):
            with self.subTest(operation=calculate.__name__), expect_public_failure(self, TypeError):
                calculate([], ["Sun"], model, custom_weights={"Sun": "2.5"})


if __name__ == "__main__":
    if len(sys.argv) > 2 and sys.argv[1] == "--snapshot":
        library = Path(sys.argv[2]).resolve()
        sys.path.insert(0, str(library))
        import kerykeion

        assert Path(kerykeion.__file__).resolve().is_relative_to(library)
        print(json.dumps(snapshot()))
    else:
        unittest.main()
