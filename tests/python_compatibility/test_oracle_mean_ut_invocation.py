"""Original ayanamsa invocation cases against the selected pinned SDK."""

import unittest

from ayanamsa_sdk_support import compare_invocations

JD = 2451545.0
INVOCATIONS = [
    ([JD], {}),
    ([], {"tjdut": JD}),
    ([], {}),
    ([], {"bad": JD}),
    ([JD, JD], {}),
    ([None], {}),
    (["not-a-day"], {}),
    ([JD], {"tjdut": JD}),
    ([JD], {"bad": JD}),
    ([], {"tjdut": JD, "bad": JD}),
    ([], {"x": JD}),
    ([JD], {"x": JD}),
    ([], {"tjdut": None}),
    ([], {"tjdut": "not-a-day"}),
    ([], {"tjdut": "2451545.0"}),
    ([], {"tjdut": 2460111.0208333335}),
]


class OracleMeanUtInvocationTests(unittest.TestCase):
    def test_selected_swiss_invocation(self):
        compare_invocations(self, "swisseph", "get_ayanamsa_ut", INVOCATIONS + [([{"kind": "float_error"}], {})])

    def test_original_leb_invocation(self):
        compare_invocations(self, "libephemeris", "get_ayanamsa_ut", INVOCATIONS)


if __name__ == "__main__":
    unittest.main()
