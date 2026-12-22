"""Original ayanamsa invocation cases against the selected pinned SDK."""

import unittest

from ayanamsa_sdk_support import compare_invocations

JD = 2451545.0
INVOCATIONS = [
    ([JD], {}),
    ([], {"tjdet": JD}),
    ([], {}),
    ([], {"bad": JD}),
    ([JD, JD], {}),
    ([None], {}),
    (["not-a-day"], {}),
    ([JD], {"tjdet": JD}),
    ([JD], {"bad": JD}),
    ([], {"tjdet": JD, "bad": JD}),
    ([], {"x": JD}),
    ([JD], {"x": JD}),
    ([], {"tjdet": None}),
    ([], {"tjdet": "not-a-day"}),
    ([], {"tjdet": "2451545.0"}),
    ([], {"tjdet": 2460111.0208333335}),
]


class OracleMeanTtInvocationTests(unittest.TestCase):
    def test_selected_swiss_invocation(self):
        compare_invocations(self, "swisseph", "get_ayanamsa", INVOCATIONS + [([{"kind": "float_error"}], {})])

    def test_original_leb_invocation(self):
        compare_invocations(self, "libephemeris", "get_ayanamsa", INVOCATIONS)


if __name__ == "__main__":
    unittest.main()
