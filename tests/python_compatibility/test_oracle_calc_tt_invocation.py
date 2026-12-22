"""Original TT positional and keyword arguments against the pinned SDKs."""

import unittest

from tt_position_sdk_support import compare

JD = 2451545.0
BASE = [2451545.0, 0]
INVOCATIONS = [
    (BASE, {}),
    (BASE + [258], {}),
    ([], {"tjdet": JD, "planet": 0}),
    ([], {}),
    ([JD], {}),
    (BASE + [2, 0], {}),
    ([], {"bad": 0}),
    (BASE, {"tjdet": JD}),
    (BASE, {"planet": 0}),
    (BASE + [258], {"flags": 258}),
    ([JD], {"planet": 0}),
    ([JD], {"bad": 0}),
    (BASE, {"bad": 0}),
    ([None, 0], {}),
    ([JD, None], {}),
    ([JD, 0.5], {}),
    (BASE, {"flags": None}),
    (BASE, {"flags": 0.5}),
    ([{"kind": "float_error"}, 0], {}),
    ([JD, {"kind": "index"}], {}),
    (BASE, {"flags": {"kind": "index"}}),
]
INVOCATIONS += [
    ([JD, 0.0], {}),
    ([{"kind": "float_error"}, None], {"flags": None}),
    ([{"kind": "float_error"}, None], {}),
    ([None, None], {}),
    ([None, None], {"flags": None}),
]
SWISS_EXTRAS = [
    (BASE, {"flags": 2**65}),
    ([JD, 2**40], {}),
    ([JD, -(2**40)], {}),
]

class OracleCalcTtInvocationTests(unittest.TestCase):
    def test_selected_swiss_invocation(self):
        compare(self, "swisseph", "calc", INVOCATIONS + SWISS_EXTRAS)

    def test_original_leb_invocation(self):
        compare(self, "libephemeris", "calc", INVOCATIONS)


if __name__ == "__main__":
    unittest.main()
