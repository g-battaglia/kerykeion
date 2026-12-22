"""Direct TT nodes/apsides preserve full native arrays, method order and clocks."""
import inspect
import math
import struct
import unittest
import warnings
from unittest.mock import patch

# The shared SDK helper guards against Python engine imports before loading the facade.
from utc_sdk_support import DATA, backend
from kerykeion import _native

JD = 2451545.0

class PublicNodApsTtTests(unittest.TestCase):
    def setUp(self): backend.ephe.select_leb(str(DATA))
    def tearDown(self): backend.ephe.reopen()
    def test_signature_complete_arrays_and_native_tt_clock(self):
        sig = inspect.signature(backend.ephe.nod_aps)
        self.assertEqual(list(sig.parameters), ['tjdet', 'planet', 'method', 'flags'])
        self.assertEqual(sig.parameters['method'].default, 1)
        self.assertEqual(sig.parameters['flags'].default, 258)
        actual = backend.ephe.nod_aps(JD, 1)
        self.assertEqual(tuple(map(len, actual)), (6, 6, 6, 6))
        self.assertTrue(all(type(word) is float for row in actual for word in row))
        ut = backend.ephe.nod_aps_ut(JD, 1)
        self.assertGreater(abs(actual[2][0] - ut[2][0]), 1e-7)
    def test_original_owner_method_order_and_independence_from_public_ut(self):
        owner = _native.LebSession(DATA)
        expected = owner.nod_aps(julian_day=JD, body=3, method=257, flags=2)
        with patch.object(backend.ephe, 'nod_aps_ut', side_effect=AssertionError('public UT')):
            actual = backend.ephe.nod_aps(JD, 3, 257, 2)
        self.assertEqual([struct.pack('>6d', *row) for row in actual],
                         [struct.pack('>6d', *row) for row in expected])
        with self.assertRaises(backend.Error) as caught:
            backend.ephe.nod_aps(JD, 10)
        self.assertEqual(str(caught.exception), 'nod_aps: nodes/apsides for body id 10 are not implemented.')
    def test_large_method_native_shapes_and_owner_lifecycle(self):
        identity = backend.ephe.data_identity()
        for method in (1 << 80, (1 << 80) | 257, -(1 << 80) - 1):
            with self.subTest(method=method), self.assertRaises(OverflowError):
                backend.ephe.nod_aps(JD, 3, method, 2)
        degree = backend.ephe.nod_aps(JD, 3, 1, 2)
        rad = backend.ephe.nod_aps(JD, 3, 1, 8194)
        self.assertAlmostEqual(rad[0][0], math.radians(degree[0][0]), places=14)
        self.assertTrue(all(row[3:] == (0.0, 0.0, 0.0) for row in degree))
        self.assertEqual(identity, backend.ephe.data_identity())
        backend.ephe.close()
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.nod_aps(JD, 3)
        backend.ephe.reopen()
        self.assertEqual(backend.ephe.nod_aps(JD, 3, 1, 2), degree)
    def test_complete_typed_object_and_operand_errors(self):
        with self.assertRaises(backend.Error) as caught:
            backend.ephe.nod_aps(JD, 10)
        self.assertEqual(str(caught.exception), 'nod_aps: nodes/apsides for body id 10 are not implemented.')
        with warnings.catch_warnings(record=True) as emitted:
            warnings.simplefilter('always')
            with self.assertRaises(TypeError) as caught:
                backend.ephe.nod_aps(None, 3)
        self.assertEqual(emitted, [])
        self.assertEqual(str(caught.exception), 'must be real number, not NoneType')
        self.assertEqual(caught.exception.__notes__, ["while processing 'tjdet'"])
        with self.assertRaises(TypeError) as caught:
            backend.ephe.nod_aps(JD, 3, None)
        self.assertEqual(str(caught.exception), "'NoneType' object cannot be interpreted as an integer")
        self.assertEqual(caught.exception.__notes__, ["while processing 'method'"])

if __name__ == '__main__':
    unittest.main()
