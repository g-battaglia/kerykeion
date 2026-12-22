"""Complete lun_occult_when_loc invocation against the selected pinned SDK."""

import unittest

from occult_oracle_support import OccultInvocationOracle

DAY = 2460310.5
SITE = [12.5, 41.9, 0.0]
CASES = [
    ([], {}), ([], {'bad': 0}), ([DAY, 0, SITE], {'tjdut': DAY}),
    ([DAY, 0, SITE, 2, False, 0], {}), ([DAY, 0, SITE], {'bad': 0}),
    ([], {'flags': 2}), ([], {'body': 0}), ([DAY], {}), ([DAY, 0], {}),
    ([], {'tjdut': DAY, 'body': 0, 'bad': 0}),
    ([None, 0, SITE], {}), (['date', 0, SITE], {}), ([[], 0, SITE], {}),
    ([None, None, None, None], {}),
    ([DAY, None, SITE], {'backwards': 32768}),
    ([DAY, 3.5, SITE], {'backwards': 32768}),
    ([DAY, [], SITE], {'backwards': 32768}),
    ([DAY, {'kind': 'callback'}, SITE], {'backwards': 32768}),
    ([DAY, 0, None], {}), ([DAY, 0, []], {}), ([DAY, 0, SITE[:2]], {}),
    ([DAY, 0, 'site'], {}), ([DAY, 0, {'kind': 'mapping'}], {}),
    ([DAY, 0, [None, 41.9, 0.0]], {}),
    ([DAY, 0, ['12.5', 41.9, 0.0]], {'backwards': 32768}),
    ([DAY, 0, [12.5, 41.9, {'kind': 'callback'}]], {}),
    ([DAY, 0, SITE], {'flags': None}), ([DAY, 0, SITE], {'flags': 'flags'}),
    ([DAY, 0, SITE], {'flags': 2.5}),
    ([DAY, 0, SITE], {'flags': 2**65, 'backwards': 32768}),
    ([DAY, 0, SITE], {'flags': 2**31, 'backwards': 32768}),
    ([DAY, 0, SITE], {'backwards': None}), ([DAY, 0, SITE], {'backwards': []}),
    ([DAY, 0, SITE], {'backwards': 'sideways'}),
    ([DAY, 0, SITE], {'backwards': {'kind': 'exit'}}),
    ([{'kind': 'callback'}, 0, SITE], {'bad': 0}),
    ([DAY, 0, SITE], {'flags': {'kind': 'callback'}, 'bad': 0}),
    ([DAY, 0, {'kind': 'len'}], {'bad': 0}),
    ([DAY, 0, {'kind': 'len'}], {}), ([DAY, 0, {'kind': 'item'}], {}),
    ([DAY, 0, SITE], {'geopos': None}),
    ([DAY, None, None], {'flags': None}), ([None, None, None], {'bad': 0}),
    ([DAY, 1, SITE], {'flags': None}),
    ([DAY, 3, SITE + [999.0]], {'backwards': 32768}),
    ([], {'tjdut': DAY, 'body': 3, 'geopos': SITE, 'flags': 2, 'backwards': 32768}),
    ([DAY, 3, SITE], {'flags': 4, 'backwards': 32768}),
    ([DAY, 3, SITE], {'flags': 2, 'backwards': 32769}),
    ([DAY, 0, [-96.797, 32.7767, 0.0]], {'flags': 2, 'backwards': 32768}),
]
SWISS_CASES = CASES + [
    ([DAY, 3, SITE], {'flags': 1, 'backwards': 32768}),
    ([], {'tjdut': DAY, 'body': 0, 'geopos': {'kind': 'item'}}),
]


class OracleOccultLocalInvocationTests(OccultInvocationOracle, unittest.TestCase):
    operation = 'lun_occult_when_loc'
    label = 'local occultation'

    def test_selected_leb_invocation(self):
        self.compare_cases('libephemeris', CASES)

    def test_selected_swiss_invocation(self):
        self.compare_cases('swisseph', SWISS_CASES)


if __name__ == '__main__':
    unittest.main()
