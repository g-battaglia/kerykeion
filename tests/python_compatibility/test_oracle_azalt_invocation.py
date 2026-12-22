"""Original horizon invocation inputs against the selected pinned SDK."""

import unittest

from angular_invocation_sdk_support import compare

OPERANDS = [2451545.0, 0, [12.5, 41.9, 0], 1013.25, 15, [270, 10, 1]]
NAMES = ["tjdut", "flag", "geopos", "atpress", "attemp", "xin"]
INVOCATIONS = [
    (OPERANDS, {}),
    ([], dict(zip(NAMES, OPERANDS))),
    *[(OPERANDS[:count], {}) for count in range(6)],
    (OPERANDS + [0], {}),
    ([], {"bad": 0}),
    *[(OPERANDS, {name: value}) for name, value in zip(NAMES, OPERANDS)],
    (OPERANDS[:-1], {"xin": OPERANDS[-1]}),
    (OPERANDS[:-1], {"bad": OPERANDS[-1]}),
    ([2451545.0, 0, [], 1013.25, 15, [270, 10, 1]], {}),
    ([2451545.0, 0, None, 1013.25, 15, [270, 10, 1]], {}),
    ([2451545.0, 0, [12.5, 41.9, 0], 1013.25, 15, []], {}),
    ([2451545.0, 0, [12.5, 41.9, 0], 1013.25, 15, [270, 10]], {}),
    ([2451545.0, 1, [12.5, 41.9, 0], 1013.25, 15, [270, 10]], {}),
    ([2451545.0, 0, [12.5, 41.9, 0, 999], 1013.25, 15, [270, 10, 1, 999]], {}),
]
SWISS_OPERANDS = [
    ([None, 0, [], None, None, []], {}),
    ([2451545.0, None, [], None, None, []], {}),
    ([2451545.0, 0.5, [], 1013.25, 15, [270, 10, 1]], {}),
    ([2451545.0, 0, [], None, 15, [270, 10, 1]], {}),
    ([2451545.0, 0, [], 1013.25, None, [270, 10, 1]], {}),
    ([2451545.0, 0, [None, 41.9, 0], 1013.25, 15, [270, 10, 1]], {}),
    ([2451545.0, 0, [12.5, 41.9, "0"], 1013.25, 15, [270, 10, 1]], {}),
    ([2451545.0, 0, [12.5, 41.9, 0], 1013.25, 15, [270, 10, None]], {}),
    (
        [
            2451545.0,
            0,
            [12.5, 41.9, 0],
            1013.25,
            15,
            [270, 10, {"kind": "float_error"}],
        ],
        {},
    ),
    ([2451545.0, 0, [12.5, 41.9, 0], {"kind": "float_error"}, 15, [270, 10, 1]], {}),
    ([2451545.0, 2**32, [12.5, 41.9, 0], 1013.25, 15, [270, 10, 1]], {}),
]

class OracleAzaltInvocationTests(unittest.TestCase):
    def test_selected_swiss_invocation(self):
        compare(self, "swisseph", "azalt", INVOCATIONS + SWISS_OPERANDS)

    def test_original_leb_invocation(self):
        compare(self, "libephemeris", "azalt", INVOCATIONS)


if __name__ == "__main__":
    unittest.main()
