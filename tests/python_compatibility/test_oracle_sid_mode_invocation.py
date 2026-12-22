"""Complete finite sidereal setter invocation outcomes; no astronomical vectors."""

import unittest

from configuration_setter_sdk_support import compare, compare_swiss_modes

BASE = [0, 0.0, 0.0]
CASES = [
    ([], {}), ([0], {}), (BASE, {}), ([], {'sidmode': 0}),
    ([], {'mode': 0}), ([], {'bad': 0}), (BASE, {'mode': 0}),
    (BASE+[0.0], {}),
    ([], {'mode': 0, 't0': 0.0, 'ayan_t0': 0.0}),
    ([0], {'t0': 0.0}), ([0], {'ayan_t0': 0.0}),
    ([0], {'mode': 0}), ([0], {'bad': 0}),
    ([None], {}), (['1'], {}), ([0.5], {}), ([True], {}), ([-1], {}),
    ([65536], {}), ([0], {'t0': None}), ([0], {'ayan_t0': None}),
    ([0], {'t0': 'unused'}), ([0], {'ayan_t0': 'unused'}),
    ([255, 2451545.0, 24.0], {}), ([255 | 1024, 2451545.0, 24.0], {}),
    ([0, {'kind': 'float_error'}, 0.0], {}),
    ([0, 0.0, {'kind': 'float_error'}], {}),
    ([0], {'t0': {'kind': 'float_error'}, 'bad': 0}),
]
SWISS_EXTRAS = [([2**65], {}), ([2**31], {}), ([-2**31-1], {}),
                ([0, {'kind': 'exit'}, 0.0], {})]


class OracleSidModeInvocationTests(unittest.TestCase):
    def test_selected_leb_invocation(self):
        compare(self, 'libephemeris', 'set_sid_mode', 'sidereal', CASES)

    def test_selected_swiss_invocation(self):
        compare(self, 'swisseph', 'set_sid_mode', 'sidereal', CASES + SWISS_EXTRAS)

    def test_original_swiss_mode_serving(self):
        cases = [([1], {}), ([255, 2451545.0, 24.0], {}), ([65536], {})]
        compare_swiss_modes(self, cases)


if __name__ == "__main__":
    unittest.main()
