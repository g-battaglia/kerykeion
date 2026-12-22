"""Public Swiss facade bootstrap in separate pinned Source/candidate processes.

Only input declarations persist. Calendar, position and callback results are
compared in RAM by the existing differential controller.
"""
import contextlib
import io
import json
import os
from pathlib import Path
import sys
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from failures import qualified_exception_class
from installed_charts_support import differential
from compatibility_paths import real_backend, select_real_backend


COMMON_CONSTANTS = (
    "BIT_ASTRO_TWILIGHT", "BIT_CIVIL_TWILIGHT", "BIT_NAUTIC_TWILIGHT", "CALC_MTRANSIT",
    "CALC_RISE", "CALC_SET", "ECL2HOR", "ECL_ANNULAR", "ECL_ANNULAR_TOTAL", "ECL_CENTRAL",
    "ECL_NONCENTRAL", "ECL_ONE_TRY", "EQU2HOR", "EVENING_FIRST", "FLG_ASTROMETRIC",
    "HELFLAG_NO_DETAILS", "HELFLAG_OPTICAL_PARAMS", "HELFLAG_VISLIM_DARK",
    "HELFLAG_VISLIM_NOMOON", "HELFLAG_VISLIM_PHOTOPIC", "HELIACAL_RISING", "HELIACAL_SETTING",
    "JUPITER", "MARS", "MORNING_LAST", "NODBIT_FOPOINT", "NODBIT_MEAN", "NODBIT_OSCU",
    "NODBIT_OSCU_BAR", "SIDBIT_ECL_DATE", "SIDBIT_NO_PREC_OFFSET", "SIDBIT_PREC_ORIG",
    "SIDBIT_SSY_PLANE", "SIDM_ALDEBARAN_15TAU", "SIDM_ARYABHATA", "SIDM_ARYABHATA_522",
    "SIDM_ARYABHATA_MSUN", "SIDM_B1950", "SIDM_BABYL_BRITTON", "SIDM_BABYL_ETPSC",
    "SIDM_BABYL_HUBER", "SIDM_BABYL_KUGLER1", "SIDM_BABYL_KUGLER2", "SIDM_BABYL_KUGLER3",
    "SIDM_DELUCE", "SIDM_DJWHAL_KHUL", "SIDM_GALALIGN_MARDYKS", "SIDM_GALCENT_0SAG",
    "SIDM_GALCENT_COCHRANE", "SIDM_GALCENT_MULA_WILHELM", "SIDM_GALCENT_RGILBRAND",
    "SIDM_GALEQU_FIORENZA", "SIDM_GALEQU_IAU1958", "SIDM_GALEQU_MULA", "SIDM_GALEQU_TRUE",
    "SIDM_HIPPARCHOS", "SIDM_J1900", "SIDM_J2000", "SIDM_JN_BHASIN", "SIDM_KRISHNAMURTI",
    "SIDM_KRISHNAMURTI_VP291", "SIDM_LAHIRI_1940", "SIDM_LAHIRI_ICRC", "SIDM_LAHIRI_VP285",
    "SIDM_RAMAN", "SIDM_SASSANIAN", "SIDM_SS_CITRA", "SIDM_SS_REVATI", "SIDM_SURYASIDDHANTA",
    "SIDM_SURYASIDDHANTA_MSUN", "SIDM_TRUE_CITRA", "SIDM_TRUE_MULA", "SIDM_TRUE_PUSHYA",
    "SIDM_TRUE_REVATI", "SIDM_TRUE_SHEORAN", "SIDM_USHASHASHI", "SIDM_VALENS_MOON",
    "SIDM_YUKTESHWAR", "VENUS",
)
LIB_CONSTANTS = (
    "HELFLAG_BELOW_HORIZON", "HELFLAG_PHOTOPIC", "HELFLAG_SCOTOPIC", "HELFLAG_VISLIM_SCOTOPIC",
)


def real_snapshot():
    from kerykeion.ephemeris_backend import backend
    ephe = backend.ephe
    ephe.set_ephe_path(backend.EPHE_DATA_PATH or None)
    names = ("JUL_CAL", "GREG_CAL", "SUN", "MOON", "MERCURY", "SATURN",
             "FLG_SWIEPH", "FLG_SPEED", "FLG_SIDEREAL", "FLG_TOPOCTR",
             "SIDM_FAGAN_BRADLEY", "SIDM_LAHIRI", "SIDM_USER",
             "SIDBIT_ECL_T0", "SIDBIT_USER_UT", "ECL_TOTAL", "ECL_PARTIAL")
    names += COMMON_CONSTANTS
    if backend.BACKEND_NAME == "libephemeris":
        names += LIB_CONSTANTS
    constants = {name: getattr(ephe, name) for name in names}
    assert all(type(value) is int for value in constants.values())
    result = {"backend": backend.BACKEND_NAME,
              "constants": constants,
              "optional": {name: hasattr(ephe, name) for name in
                           ("get_saros_number", "sol_eclipse_max_time", "calc_solar_eclipse_duration")}}
    for calendar in (0, 1):
        for fields in ((2000, 1, 1, 12.0), (-400, 3, 15, 3.25)):
            day = ephe.julday(*fields, calendar)
            result[str((calendar, fields))] = [day.hex(), list(ephe.revjul(day, calendar))]
    for mode in (0, 1):
        ephe.set_sid_mode(mode)
        words, flags = ephe.calc_ut(2451545.25, ephe.MOON, 258 | 65536)
        result["position/" + str(mode)] = [[value.hex() for value in words], flags]
    ephe.set_sid_mode(0)

    return result


def generic_provider_snapshot():
    """The original common provider recipe, without native calculations."""
    from kerykeion.ephemeris_backend import backend
    events = []
    class Provider:
        FLG_SWIEPH, FLG_SPEED, FLG_SIDEREAL = 2, 256, 65536
        SIDM_LAHIRI = 1
        def set_ephe_path(self, path): events.append(["path", path])
        def set_sid_mode(self, mode, *arguments): events.append(["mode", mode, list(arguments)])
        def reset_session(self): events.append(["reset"])
    with patch.object(backend, "ephe", Provider()):
        with backend.ephemeris_session(zodiac_type="Sidereal", sidereal_mode="LAHIRI", ephe_path="owned/path") as flags:
            events.append(["yield", flags])
    return events


def snapshot():
    """Retain the historical Swiss real-facade and common-provider snapshot."""
    result = real_snapshot()
    result["provider"] = generic_provider_snapshot()
    return result


class LibSessionProvider:
    """Expose the session path and frame, deliberately omitting the mode setter."""

    FLG_SWIEPH, FLG_SPEED, FLG_SIDEREAL = 2, 256, 65536
    SIDM_LAHIRI = 1

    def __init__(self, events):
        self.events = events
        self.path = None

    def set_ephe_path(self, path):
        self.events.append(["path", path])
        self.path = path

    def get_library_path(self):
        # The 6.1.1 facade reads back the path before applying the frame.
        return self.path

    def set_sid_mode(self, mode, *arguments):
        self.events.append(["mode", mode, list(arguments)])

    def reset_session(self):
        self.events.append(["reset"])


def lib_provider_snapshot():
    """Record Lib's public cleanup reapplication on an explicit provider."""
    from kerykeion.ephemeris_backend import backend
    events = []

    class Provider(LibSessionProvider):
        def set_calc_mode(self, mode):
            self.events.append(["calc_mode", mode])

    with patch.object(backend, "ephe", Provider(events)):
        with backend.ephemeris_session(zodiac_type="Sidereal", sidereal_mode="LAHIRI", ephe_path="owned/path") as flags:
            events.append(["yield", flags])
    return {"provider": events}


def lib_cleanup_snapshot():
    """Keep cleanup callback precedence visible on success and failed entries."""
    from kerykeion.ephemeris_backend import backend
    result = {}
    scenarios = (
        ("reset", True, False, False, False, False, False),
        ("mode", False, True, False, False, False, False),
        ("reset-and-mode", True, True, False, False, False, False),
        ("body-reset-and-mode", True, True, True, False, False, False),
        ("invalid-entry-reset-and-mode", True, True, False, True, False, False),
        ("direct-reset-and-mode", True, True, False, False, True, False),
        ("close-and-mode", True, True, False, False, False, True),
    )
    for label, reset_error, mode_error, body_error, invalid, direct, close in scenarios:
        events = []

        class Provider(LibSessionProvider):
            def reset_session(self):
                super().reset_session()
                if reset_error:
                    raise RuntimeError("caller reset refusal")

            def close(self):
                self.events.append(["close"])
                if reset_error:
                    raise RuntimeError("caller close refusal")

            def set_calc_mode(self, mode):
                self.events.append(["calc_mode", mode])
                if mode_error:
                    raise LookupError("caller mode refusal")

        provider = Provider(events)
        if close:
            provider.reset_session = None
        with patch.object(backend, "ephe", provider):
            try:
                if direct:
                    backend.reset_ephemeris_session()
                else:
                    with backend.ephemeris_session(
                        zodiac_type="bad" if invalid else "Sidereal",
                        sidereal_mode="LAHIRI", ephe_path="owned/path",
                    ) as flags:
                        events.append(["yield", flags])
                        if body_error:
                            raise ValueError("application body refusal")
            except Exception as error:
                value = {"error": qualified_exception_class(type(error))}
            else:
                value = {"unexpected_success": True}
        result[label] = {"events": events, **value}
    return result


def lib_generic_provider_snapshot():
    """Require the missing setter to fail during cleanup, not during entry."""
    from kerykeion.ephemeris_backend import backend
    events = []
    try:
        with patch.object(backend, "ephe", LibSessionProvider(events)):
            with backend.ephemeris_session(zodiac_type="Sidereal", sidereal_mode="LAHIRI", ephe_path="owned/path") as flags:
                events.append(["yield", flags])
    except AttributeError as error:
        if error.name != "set_calc_mode":
            raise
        value = {"error": qualified_exception_class(type(error))}
    else:
        raise AssertionError("Lib cleanup accepted a provider without its required mode setter")
    return {"provider": events, **value}


def lib_native_mode_cleanup_snapshot():
    """Replace only reset; cleanup must retain the real native provider setter."""
    import inspect
    from kerykeion.ephemeris_backend import backend
    ephe = backend.ephe
    assert backend.BACKEND_NAME == ephe.__name__ == "libephemeris"
    assert inspect.isbuiltin(ephe.set_calc_mode)
    assert inspect.isbuiltin(ephe.reset_session)
    original = ephe.get_calc_mode()
    result = {}
    try:
        for label, direct, reset_error in (
            ("session", False, False),
            ("direct-reset", True, False),
            ("reset-error", False, True),
        ):
            events = []
            ephe.set_calc_mode("auto")

            def reset():
                events.append(["reset", ephe.get_calc_mode()])
                ephe.set_calc_mode("skyfield")
                if reset_error:
                    raise RuntimeError("caller partial reset refusal")

            with patch.object(ephe, "reset_session", reset):
                try:
                    if direct:
                        backend.reset_ephemeris_session()
                    else:
                        with backend.ephemeris_session() as flags:
                            events.append(["yield", flags, ephe.get_calc_mode()])
                except Exception as error:
                    value = {"error": qualified_exception_class(type(error))}
                else:
                    value = {"returned": None}
            result[label] = {"events": events, "mode": ephe.get_calc_mode(), **value}
            assert ephe.get_calc_mode() == original
            assert inspect.isbuiltin(ephe.set_calc_mode)
            assert inspect.isbuiltin(ephe.reset_session)

        for label, direct, invalid, body_error in (
            ("native-session", False, False, False),
            ("native-direct-reset", True, False, False),
            ("native-invalid-entry", False, True, False),
            ("native-body-error", False, False, True),
        ):
            events = []
            ephe.set_calc_mode("auto")
            try:
                if direct:
                    backend.reset_ephemeris_session()
                else:
                    with backend.ephemeris_session(zodiac_type="bad" if invalid else None) as flags:
                        events.append(["yield", flags, ephe.get_calc_mode()])
                        if body_error:
                            raise ValueError("application native mode refusal")
            except Exception as error:
                value = {"error": qualified_exception_class(type(error))}
            else:
                value = {"returned": None}
            result[label] = {"events": events, "mode": ephe.get_calc_mode(), **value}
            assert ephe.get_calc_mode() == original

        native_setter = ephe.set_calc_mode
        for label, mode_error in (("mode-hook", False), ("mode-hook-error", True)):
            events = []
            native_setter("auto")

            def setter(mode):
                events.append(["calc_mode", mode])
                native_setter(mode)
                if mode_error:
                    raise LookupError("caller native mode refusal")

            with patch.object(ephe, "set_calc_mode", setter):
                try:
                    with backend.ephemeris_session() as flags:
                        events.append(["yield", flags, ephe.get_calc_mode()])
                        if mode_error:
                            raise ValueError("application mode-hook refusal")
                except Exception as error:
                    value = {"error": qualified_exception_class(type(error))}
                else:
                    value = {"returned": None}
            result[label] = {"events": events, "mode": ephe.get_calc_mode(), **value}
            assert ephe.get_calc_mode() == original
    finally:
        ephe.set_calc_mode(original)
    return result


class BootstrapDifferentialTests(unittest.TestCase):
    def test_public_swiss_constants_calendar_and_callback_outcomes(self):
        differential(self, Path(__file__))


class LibBootstrapDifferentialTests(unittest.TestCase):
    """Keep real Lib parity and both synthetic callback scopes explicit."""

    def setUp(self):
        self.assertEqual(real_backend(), "libephemeris", "Lib bootstrap requires explicit Lib qualification")

    def test_matched_lib_constants_calendar_and_positions(self):
        differential(self, Path(__file__), snapshot="--real-snapshot")

    def test_matched_lib_common_provider_reports_missing_mode_setter(self):
        differential(self, Path(__file__), snapshot="--lib-common-provider-snapshot")

    def test_matched_lib_provider_records_mode_reapplication(self):
        differential(self, Path(__file__), snapshot="--lib-provider-snapshot")
        differential(self, Path(__file__), snapshot="--lib-cleanup-snapshot")
        differential(self, Path(__file__), snapshot="--lib-native-mode-cleanup-snapshot")


class TypedLifecycleTests(unittest.TestCase):
    def setUp(self):
        from kerykeion.ephemeris_backend import backend
        self.backend = backend
        backend.ephe.select_swiss()
        backend.ephe.set_ephe_path(backend.EPHE_DATA_PATH or None)

    def tearDown(self):
        self.backend.ephe.select_swiss()
        self.backend.ephe.set_ephe_path(self.backend.EPHE_DATA_PATH or None)

    def test_close_reopen_and_reselection_preserve_public_lifecycle(self):
        ephe = self.backend.ephe
        self.assertEqual(ephe.selected_backend, "swiss")
        ephe.close()
        self.assertTrue(ephe.is_closed)
        self.assertIsInstance(ephe.julday(2000, 1, 1), float)
        with self.assertRaises(self.backend.EpheSessionClosedError):
            ephe.calc_ut(2451545.0, 0)
        ephe.reopen()
        self.assertFalse(ephe.is_closed)
        ephe.reopen()
        self.assertEqual(len(ephe.calc_ut(2451545.0, 0)[0]), 6)
        ephe.close()
        ephe.select_analytical()
        self.assertFalse(ephe.is_closed)
        self.assertEqual(ephe.selected_backend, "analytical")
        self.assertEqual(ephe.__name__, "swisseph")
        self.assertEqual(ephe.calc_ut(2451545.0, 0)[1] & 7, 4)

    def test_ordinary_facade_methods_preserve_public_signatures_and_overrides(self):
        import inspect
        ephe = self.backend.ephe
        for name in ("julday", "houses_ex2", "calc_ut"):
            with self.subTest(name=name):
                before = getattr(ephe, name)
                signature = inspect.signature(before)
                documentation = before.__doc__
                def replacement(*args, **kwargs):
                    return ("owned", args, kwargs)
                with patch.object(ephe, name, replacement):
                    self.assertEqual(getattr(ephe, name)(1, owned=2), ("owned", (1,), {"owned": 2}))
                after = getattr(ephe, name)
                self.assertEqual(inspect.signature(after), signature)
                self.assertEqual(after.__doc__, documentation)

    def test_failed_candidate_keeps_previous_selection_and_closed_state(self):
        ephe = self.backend.ephe
        missing = str(Path(__file__).parent / "missing-bootstrap-owner.leb")
        for closed in (False, True):
            with self.subTest(closed=closed):
                ephe.select_analytical()
                if closed:
                    ephe.close()
                with self.assertRaises(Exception):
                    ephe.select_leb(missing)
                self.assertEqual(ephe.selected_backend, "analytical")
                self.assertEqual(ephe.is_closed, closed)

    def test_active_scope_refuses_mutation_and_releases_after_error(self):
        ephe = self.backend.ephe
        for name in ("close", "reopen", "select_swiss", "select_analytical"):
            with self.subTest(name=name):
                with self.backend.ephemeris_session():
                    with self.assertRaises(RuntimeError):
                        getattr(ephe, name)()
                getattr(ephe, name)()
                ephe.select_swiss()

    def test_missing_optional_capability_and_public_callback_override(self):
        ephe = self.backend.ephe
        for name in ("get_saros_number", "sol_eclipse_max_time", "calc_solar_eclipse_duration"):
            with self.subTest(name=name):
                self.assertFalse(hasattr(ephe, name))
                with patch.object(ephe, name, lambda *args: "owned", create=True):
                    self.assertEqual(getattr(ephe, name)(1), "owned")
                self.assertFalse(hasattr(ephe, name))


class PublicBackendInfrastructureTests(unittest.TestCase):
    def test_public_logger_name_and_reentrant_lock(self):
        from kerykeion.ephemeris_backend import backend

        self.assertEqual(backend.logger.name, "kerykeion.ephemeris_backend.backend")
        with backend.EPHEMERIS_LOCK:
            with backend.EPHEMERIS_LOCK:
                self.assertIsNotNone(backend.EPHEMERIS_LOCK)


class LibTypedLifecycleTests(TypedLifecycleTests):
    """SDK4 native lifecycle; the original Swiss methods remain a separate gate."""

    def setUp(self):
        from kerykeion.ephemeris_backend import backend
        self.backend = backend
        select_real_backend(backend.ephe)
        backend.ephe.set_ephe_path(backend.EPHE_DATA_PATH or None)

    def tearDown(self):
        select_real_backend(self.backend.ephe)
        self.backend.ephe.set_ephe_path(self.backend.EPHE_DATA_PATH or None)

    def test_close_reopen_and_reselection_preserve_public_lifecycle(self):
        ephe = self.backend.ephe
        self.assertEqual(ephe.selected_backend, "leb")
        ephe.close()
        self.assertTrue(ephe.is_closed)
        self.assertIsInstance(ephe.julday(2000, 1, 1), float)
        with self.assertRaises(self.backend.EpheSessionClosedError):
            ephe.calc_ut(2451545.0, 0)
        ephe.reopen()
        self.assertFalse(ephe.is_closed)
        ephe.reopen()
        self.assertEqual(len(ephe.calc_ut(2451545.0, 0)[0]), 6)
        self.assertEqual(ephe.selected_backend, "leb")
        self.assertEqual(ephe.__name__, "libephemeris")
        self.assertEqual(ephe.data_identity()["engine"], "libephemeris")

    def test_failed_candidate_keeps_previous_selection_and_closed_state(self):
        ephe = self.backend.ephe
        missing = str(Path(__file__).parent / "missing-bootstrap-owner.leb")
        for closed in (False, True):
            with self.subTest(closed=closed):
                ephe.reopen()
                if closed:
                    ephe.close()
                with self.assertRaises(Exception):
                    ephe.select_leb(missing)
                self.assertEqual(ephe.selected_backend, "leb")
                self.assertEqual(ephe.is_closed, closed)

    def test_active_scope_refuses_mutation_and_releases_after_error(self):
        ephe = self.backend.ephe
        for name in ("close", "reopen", "select_swiss", "select_analytical"):
            with self.subTest(name=name):
                with self.backend.ephemeris_session():
                    with self.assertRaises(RuntimeError):
                        getattr(ephe, name)()
                self.assertEqual(ephe.selected_backend, "leb")
                # The scope has released the actual owner even when the
                # rejected operation names an unavailable optional engine.
                ephe.close()
                ephe.reopen()
                self.assertFalse(ephe.is_closed)

    def test_missing_optional_capability_and_public_callback_override(self):
        """Native optional entries remain available after a public override."""
        ephe = self.backend.ephe
        for name in ("get_saros_number", "sol_eclipse_max_time", "calc_solar_eclipse_duration"):
            with self.subTest(name=name):
                self.assertTrue(hasattr(ephe, name))
                with patch.object(ephe, name, lambda *args: "owned"):
                    self.assertEqual(getattr(ephe, name)(1), "owned")
                self.assertTrue(hasattr(ephe, name))


if __name__ == "__main__":
    snapshots = {
        "--snapshot": snapshot,
        "--real-snapshot": real_snapshot,
        "--lib-common-provider-snapshot": lib_generic_provider_snapshot,
        "--lib-provider-snapshot": lib_provider_snapshot,
        "--lib-cleanup-snapshot": lib_cleanup_snapshot,
        "--lib-native-mode-cleanup-snapshot": lib_native_mode_cleanup_snapshot,
    }
    if len(sys.argv) > 1 and sys.argv[1] in snapshots:
        sys.path.insert(0, sys.argv[-1])
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            from kerykeion.ephemeris_backend import backend
            if sys.argv[1] != "--snapshot" and backend.BACKEND_NAME != os.environ["KERYKEION_BACKEND"]:
                raise AssertionError("bootstrap worker imported a different backend")
            value = snapshots[sys.argv[1]]()
        print(json.dumps(value, ensure_ascii=True))
    else:
        native_lib = real_backend() == "libephemeris"
        bootstrap = "LibBootstrapDifferentialTests" if native_lib else "BootstrapDifferentialTests"
        lifecycle = "LibTypedLifecycleTests" if native_lib else "TypedLifecycleTests"
        unittest.main(defaultTest=[bootstrap, lifecycle, "PublicBackendInfrastructureTests"])
