"""Public admission checks shared by local and fixed-time eclipses."""

from compatibility_paths import EPHE_DIR, real_backend
from raw_eclipse_sdk_support import compare_swiss
from utc_sdk_support import DATA, backend


class EclipseObserverInvocationChecks:
    def setUp(self):
        owner = backend.ephe
        if real_backend() == 'libephemeris':
            owner.select_leb(DATA)
        else:
            owner.select_swiss()
            owner.set_ephe_path(EPHE_DIR)
        self.addCleanup(owner.reopen)
        self.operation = getattr(owner, self.operation_name)

    def assert_lib_binding(self):
        backend.ephe.close()
        with self.assertRaises(TypeError) as caught:
            self.operation(None, *([None] if self.site else []), flags=None, bad=0)
        self.assertEqual(
            str(caught.exception), f"{self.operation_name}() got an unexpected keyword argument 'bad'"
        )

    def assert_c_argument_order(self):
        failure = RuntimeError(self.date_error)
        failure.add_note(self.date_note)

        class Date:
            def __float__(self):
                raise failure

        backend.ephe.close()
        rest = [None] if self.site else []
        with self.assertRaises(RuntimeError) as caught:
            self.operation(Date(), *rest, bad=0)
        self.assertIs(caught.exception, failure)
        self.assertEqual(failure.__notes__, [self.date_note])
        self.assertIsNone(failure.__cause__)
        self.assertIsNone(failure.__context__)
        with self.assertRaises(TypeError) as caught:
            self.operation(self.day, *rest, flags=None)
        self.assertEqual(str(caught.exception), "'NoneType' object cannot be interpreted as an integer")
        with self.assertRaises(TypeError) as caught:
            self.operation(self.day, *rest, bad=0)
        # CPython 3.13 patch releases can use either spelling. The selected
        # SDK oracle independently checks exact text on the installed runtime.
        self.assertIn(str(caught.exception), (
            "'bad' is an invalid keyword argument for this function",
            "this function got an unexpected keyword argument 'bad'",
        ))

    def assert_c_custom_coordinate_rejected(self):
        class Height:
            def __float__(self):
                raise AssertionError('rejected coordinate callback')

        with self.assertRaises(TypeError) as caught:
            self.operation(self.day, (*self.site[:2], Height()))
        self.assertEqual(
            str(caught.exception), f'swisseph.{self.operation_name}: geopos: item 2 must be a float or int'
        )

    def assert_c_site_errors(self):
        failure = RuntimeError(f'original {self.site_kind} item')
        note = f'original {self.site_kind} item note'
        failure.add_note(note)

        class Site:
            def __len__(self):
                raise RuntimeError('original site length')

            def __getitem__(self, index):
                raise failure

        with self.assertRaises(TypeError) as caught:
            self.operation(self.day, Site())
        self.assertEqual(
            str(caught.exception), f'swisseph.{self.operation_name}: geopos: is not a sequence of length >= 3'
        )
        self.assertIsNone(caught.exception.__context__)
        self.assertIsNone(caught.exception.__cause__)

        class ItemSite(Site):
            def __len__(self):
                return 3

        with self.assertRaises(RuntimeError) as caught:
            self.operation(self.day, ItemSite())
        self.assertIs(caught.exception, failure)
        self.assertEqual(failure.__notes__, [note])

    def assert_c_full_result(self):
        args = [self.day]
        kwargs = {'tjdut': self.day, 'flags': 32770}
        if self.site:
            args.append(self.site)
            # Only three words are part of the Swiss site. The fourth is
            # deliberately outside the numeric domain and must remain unread.
            kwargs['geopos'] = (*self.site, object())
        args.append(32770)
        if self.search:
            args.append(2)
            kwargs['backwards'] = 2
        self.assertEqual(self.operation(**kwargs), self.operation(*args))
        compare_swiss(self, self.operation_name, [args])

    def assert_c_jpl_outcome(self):
        args = (self.day, self.site, 1, False) if self.search else (self.day, self.site, 1)
        compare_swiss(self, self.operation_name, [args])
