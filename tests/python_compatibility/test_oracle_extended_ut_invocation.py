"""Original ayanamsa invocation cases against the selected pinned SDK."""

import unittest

from ayanamsa_sdk_support import compare_invocations

JD = 2451545.0
CASES = [
    ([JD], {}),
    ([], {"tjdut": JD}),
    ([JD, 2], {}),
    ([], {"tjdut": JD, "flags": 2}),
    ([2460111.0208333335], {"flags": 64}),
    ([], {}),
    ([], {"flags": 2}),
    ([], {"bad": JD}),
    ([JD, 2, 2], {}),
    ([JD], {"tjdut": JD}),
    ([JD, 2], {"flags": 2}),
    ([JD], {"bad": JD}),
    ([], {"tjdut": JD, "bad": JD}),
    ([], {"tjdut": JD, "flags": 2, "bad": JD}),
    ([None], {}),
    (["not-a-day"], {}),
    (["2451545.0"], {}),
    ([JD, None], {}),
    ([JD, "2"], {}),
    ([JD, 2.0], {}),
    ([None, "2"], {}),
    (["not-a-day", None], {}),
    ([None], {"tjdut": JD}),
    ([None], {"bad": JD}),
    ([JD, None], {"bad": JD}),
    ([], {"flags": None, "bad": JD}),
    ([], {"tjdut": None, "flags": None}),
    ([], {"flags": 2, "tjdut": "not-a-day"}),
    ([JD], {"flags": False}),
    ([JD], {"flags": {"kind": "index"}}),
    ([JD], {"flags": {"kind": "int_only"}}),
    ([{"kind": "float_error"}], {}),
    ([{"kind": "float_error"}, "2"], {}),
    ([JD, {"kind": "index_error"}], {}),
]
SWISS_INTEGER_CASES = [
    ([JD, value], {}) for value in (2**80, -(2**80), 2**31, -(2**31) - 1)
]


class ExtendedUtInvocationOracleTests(unittest.TestCase):
    def test_swiss_invocation(self):
        compare_invocations(self, "swisseph", "get_ayanamsa_ex_ut", CASES + SWISS_INTEGER_CASES)

    def test_leb_invocation(self):
        compare_invocations(self, "libephemeris", "get_ayanamsa_ex_ut", CASES)


if __name__ == "__main__":
    unittest.main()
