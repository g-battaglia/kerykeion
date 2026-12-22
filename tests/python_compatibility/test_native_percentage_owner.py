"""Public percentage results against the immutable source implementation."""

import json
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from failures import qualified_exception_class
from installed_differential import differential


CASES = (
    {}, {"a": 0.0}, {"a": -0.0}, {"a": 1.0, "b": 1.0, "c": 1.0},
    {"a": 1e16, "b": 1.0, "c": -1e16}, {"a": 1e18, "b": 1.0, "c": -1e18},
    {"a": 2**53 + 1, "b": 3, "c": -(2**53)},
    {"a": 2**64 + 1, "b": 3, "c": -(2**64)},
    {"a": 2**53 + 1, "b": 3.0, "c": -(2**53)},
    {"a": 2**2000, "b": 1, "c": -(2**2000)},
    {"a": 2**2000, "b": 2**2000},
    {"a": float("nan")}, {"a": float("inf")},
    {"a": -float("inf")}, {"a": sys.float_info.max},
)


def snapshot():
    from kerykeion.utilities.core import distribute_percentages_to_100

    outcomes = {}
    for index, values in enumerate(CASES):
        try:
            result = distribute_percentages_to_100(values)
        except Exception as error:
            outcome = {"error": qualified_exception_class(type(error))}
        else:
            outcome = {"type": type(result).__name__, "items": list(result.items())}
        outcomes[str(index)] = outcome
    return outcomes


class PublicPercentageTests(unittest.TestCase):
    def test_numeric_results_and_error_classes_match_pinned_source(self):
        differential(self, Path(__file__))

    def test_ordered_ties_preserve_inputs_and_own_the_result(self):
        from kerykeion.utilities.core import distribute_percentages_to_100

        for values, expected in (
            ({}, []),
            ({"a": 0.0}, [("a", 0)]),
            ({"a": 1.0, "b": 1.0, "c": 1.0}, [("a", 34), ("b", 33), ("c", 33)]),
        ):
            with self.subTest(values=values):
                before = list(values.items())
                result = distribute_percentages_to_100(values)
                self.assertEqual(list(result.items()), expected)
                self.assertIsNot(result, values)
                self.assertEqual(list(values.items()), before)

    def test_cancellation_keeps_order_and_python_integer_capacity(self):
        from kerykeion.utilities.core import distribute_percentages_to_100

        results = []
        for magnitude in (1e16, 1e18):
            values = {"a": magnitude, "b": 1.0, "c": -magnitude}
            with self.subTest(magnitude=magnitude):
                before = list(values.items())
                result = distribute_percentages_to_100(values)
                self.assertEqual(result["b"], 100)
                self.assertEqual(sum(result.values()), 100)
                self.assertEqual(list(result), list(values))
                self.assertTrue(all(type(value) is int for value in result.values()))
                self.assertEqual(list(values.items()), before)
                results.append(result)
        self.assertTrue(any(abs(value) > 2**63 for value in results[-1].values()))


if __name__ == "__main__":
    if len(sys.argv) > 2 and sys.argv[1] == "--snapshot":
        library = Path(sys.argv[2]).resolve()
        sys.path.insert(0, str(library))
        import kerykeion

        assert Path(kerykeion.__file__).resolve().is_relative_to(library)
        print(json.dumps(snapshot()))
    else:
        unittest.main()
