"""Exercise the shared 6.1.1 and 7.x public position-only score API."""

import unittest
from collections import UserDict, UserList, defaultdict

from kerykeion.relationship_score.v2 import calculator, factory, score_positions
from kerykeion.schemas.exceptions import KerykeionException

POINTS = {"Sun": 0, "Moon": 30, "Ascendant": 60, "Venus": 90, "Mars": 120}


class ScorePositionTests(unittest.TestCase):
    def test_factory_exposes_the_same_calculator_functions(self):
        self.assertIs(factory.validate_positions, calculator.validate_positions)
        self.assertIs(factory.score_positions, score_positions)

    def test_validate_positions_copies_only_required_longitudes_in_profile_order(self):
        values = UserDict(dict(reversed(list(POINTS.items()))))
        values["unused"] = None
        result = calculator.validate_positions(values=values)
        self.assertEqual(list(result), list(POINTS))
        self.assertEqual(result, POINTS)
        self.assertTrue(all(type(value) is float for value in result.values()))
        result["Sun"] = 180.0
        self.assertEqual(values["Sun"], 0)

    def test_validator_rejects_invalid_coordinates_without_scoring(self):
        for value in (True, None, "30", float("inf"), float("nan"), -1, 360, 10**500):
            with self.subTest(value=value), self.assertRaises(KerykeionException):
                calculator.validate_positions(dict(POINTS, Moon=value))

    def test_missing_longitude_does_not_invoke_mapping_default(self):
        values = defaultdict(float, POINTS)
        del values["Moon"]
        with self.assertRaisesRegex(KerykeionException, "requires Moon"):
            score_positions(values, POINTS)
        self.assertNotIn("Moon", values)

    def test_mapping_read_error_is_not_a_missing_point(self):
        failure = RuntimeError("could not read longitude")

        class Unavailable(UserDict):
            def __getitem__(self, key):
                raise failure

        with self.assertRaises(RuntimeError) as raised:
            score_positions(Unavailable(POINTS), POINTS)
        self.assertIs(raised.exception, failure)

    def test_integer_overflow_is_a_domain_error(self):
        for value in (10**500, -(10**500)):
            with self.subTest(positive=value > 0), self.assertRaises(KerykeionException):
                score_positions(dict(POINTS, Mars=value), POINTS)

    def test_subject_names_accept_two_string_sequences_but_not_strings(self):
        for names in (["one", "two"], UserList(["one", "two"])):
            with self.subTest(sequence=type(names)):
                score = score_positions(POINTS, POINTS, subject_names=names)
                self.assertEqual(list(score.subject_names), ["one", "two"])
        for names in ("AB", b"AB", {0: "A", 1: "B"}, {"A", "B"}, ["A", 1]):
            with self.subTest(names=names), self.assertRaises(KerykeionException):
                score_positions(POINTS, POINTS, subject_names=names)
