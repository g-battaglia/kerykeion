"""Selected occultation invocation through real native owners."""

from compatibility_paths import EPHE_DIR, real_backend
from raw_eclipse_sdk_support import compare_swiss
from utc_sdk_support import DATA, backend

DAY = 2460310.5
SITE = (12.5, 41.9, 0.0)


class OccultInvocationChecks:
    def setUp(self):
        owner = backend.ephe
        if real_backend() == 'libephemeris':
            owner.select_leb(DATA)
        else:
            owner.select_swiss()
            owner.set_ephe_path(EPHE_DIR)
        self.addCleanup(owner.reopen)
        self.operation = getattr(owner, self.operation_name)

    def assert_free_binding(self, *args):
        backend.ephe.close()
        with self.assertRaises(TypeError) as caught:
            self.operation(DAY, 1, *args, bad=0)
        self.assertEqual(
            str(caught.exception), f"{self.operation_name}() got an unexpected keyword argument 'bad'"
        )

    def assert_c_callback_before_keyword(self, failure, *args):
        class Date:
            def __float__(self):
                raise failure

        backend.ephe.close()
        with self.assertRaises(RuntimeError) as caught:
            self.operation(Date(), 0, *args, bad=0)
        self.assertIs(caught.exception, failure)
        self.assertEqual(failure.__notes__, self.callback_notes)
        self.assertIsNone(failure.__cause__)
        self.assertIsNone(failure.__context__)

    def assert_body_id_limits(self, *site):
        """Check target width with the owner already closed by the calling test."""
        for body in (2**31, -(2**31) - 1, 2**32, -(2**32), 2**80, -(2**80)):
            with self.subTest(body=body), self.assertRaises(OverflowError):
                self.operation(DAY, body, *site)
        for body in (-(2**31), 2**31 - 1):
            with self.subTest(body=body), self.assertRaises(backend.EpheSessionClosedError):
                self.operation(DAY, body, *site)

    def assert_c_integer_errors(self, invalid_site=(), valid_site=(), **kwargs):
        backend.ephe.close()
        with self.assertRaises(TypeError) as caught:
            self.operation(DAY, 1, *invalid_site, flags=None)
        self.assertEqual(str(caught.exception), "'NoneType' object cannot be interpreted as an integer")
        with self.assertRaises(OverflowError) as caught:
            self.operation(DAY, 0, *valid_site, flags=2**31, **kwargs)
        self.assertEqual(str(caught.exception), 'signed integer is greater than maximum')
        self.assert_body_id_limits(*valid_site)

    def assert_lib_invalid_target(self, *args):
        backend.ephe.close()
        with self.assertRaises(TypeError) as caught:
            self.operation(DAY, None, *args, backwards=32768)
        self.assertEqual(str(caught.exception), 'body must be an integer or a star name')
        self.assertEqual(caught.exception.__notes__, ["while processing 'body'"])

    def compare_native(self, *args):
        compare_swiss(self, self.operation_name, [args])
