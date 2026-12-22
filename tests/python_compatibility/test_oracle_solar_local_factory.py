"""Complete public solar models from a local search."""

import unittest

from eclipse_factory_oracle_support import compare_factory


class OracleLocalSolarFactoryTests(unittest.TestCase):
    def test_complete_tropical_and_sidereal_models(self):
        compare_factory(self, 'local', 'solar_eclipses')


if __name__ == '__main__':
    unittest.main()
