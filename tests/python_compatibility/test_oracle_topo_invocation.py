"""Complete finite observer invocation outcomes; no astronomical vectors."""

import unittest

from configuration_setter_sdk_support import compare

BASE = [1.0, 2.0, 3.0]
CASES = [
    ([], {}), ([1.0], {}), ([1.0, 2.0], {}), (BASE, {}),
    (BASE, {'lon': 1.0}), (BASE+[4.0], {}), ([], {'bad': 0}),
    ([1.0, 'bad', 3.0], {}),
    ([], {'lon': 1, 'lat': 2, 'alt': 3}),
    ([], {'lon': 1, 'lat': 2}),
    ([], {'lon': 1}), ([], {'lat': 2}),
    ([1, 2], {'lon': 1}), ([1, 2], {'bad': 0}),
    ([None, 2, 3], {}), ([1, None, 3], {}), ([1, 2, None], {}),
    (['1', 2, 3], {}), ([1, 2, '3'], {}),
    ([361, 91, 0], {}), ([361, 0, 0], {}), ([0, 91, 0], {}),
    ([1, 2, -20], {}),
    ([{'kind': 'float_error'}, 2, 3], {}),
    ([1, {'kind': 'float_error'}, 3], {}),
    ([1, 2], {'lon': {'kind': 'float_error'}}),
    ([{'kind': 'float_error'}], {'lat': 2, 'bad': 0}),
]
SWISS_EXTRAS = [([1, 2, {'kind': 'float_error'}], {}),
                ([{'kind': 'exit'}, 2, 3], {})]


class OracleTopoInvocationTests(unittest.TestCase):
    def test_selected_leb_invocation(self):
        compare(self, 'libephemeris', 'set_topo', 'observer', CASES)

    def test_selected_swiss_invocation(self):
        compare(self, 'swisseph', 'set_topo', 'observer', CASES + SWISS_EXTRAS)


if __name__ == "__main__":
    unittest.main()
