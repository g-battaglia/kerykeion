"""Public UT node/apse calls through the selected native owner."""
import unittest

from test_public_nod_aps_tt_invocation import NodeInvocationChecks


class PublicNodApsUtInvocationTests(NodeInvocationChecks, unittest.TestCase):
    operation_name = "nod_aps_ut"
    day_name = "tjdut"


if __name__ == "__main__":
    unittest.main()
