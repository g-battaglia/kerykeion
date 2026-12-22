"""Native default selection and explicit optional-Swiss failure contracts."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import textwrap
import tomllib
import unittest


class NativeBackendDefaults(unittest.TestCase):
    def fresh(self, source, *, backend=None, extra=None):
        environment = os.environ.copy()
        for name in ("KERYKEION_BACKEND", "KERYKEION_LEB_MODE", "KERYKEION_LEB_FILE",
                     "LIBEPHEMERIS_LEB", "PYTHONHOME"):
            environment.pop(name, None)
        if backend is not None:
            environment["KERYKEION_BACKEND"] = backend
        environment.update(extra or {})
        environment["PYTHONDONTWRITEBYTECODE"] = "1"
        result = subprocess.run(
            [sys.executable, "-B", "-c", textwrap.dedent(source)],
            env=environment, capture_output=True, text=True, check=False, timeout=90,
        )
        self.assertEqual(result.returncode, 0, result.stderr)
        return json.loads(result.stdout)

    def test_absent_blank_and_explicit_requests_use_native_libephemeris(self):
        source = """
            import json
            import sys
            import kerykeion
            from kerykeion import _native
            from kerykeion.ephemeris_backend import backend
            assert backend.BACKEND_NAME == 'libephemeris'
            assert kerykeion.BACKEND_NAME == backend.BACKEND_NAME
            assert backend.ephe.selected_backend == 'leb'
            assert backend.ephe.__name__ == 'libephemeris'
            # This argument-only native operation needs no ephemeris image.
            assert backend.ephe.julday(2000, 1, 1, 12.0) == 2451545.0
            assert 'libephemeris' not in sys.modules
            assert 'swisseph' not in sys.modules
            print(json.dumps({'selected': backend.ephe.selected_backend,
                              'version': backend.ephe.__version__,
                              'swiss_compiled': hasattr(_native, 'NativeSwissSession')}))
        """
        # The installed handle reports the linked Rust crate, not the version
        # of the Python SDK installed separately in a reference interpreter.
        lockfile = Path(__file__).resolve().parents[2] / "Cargo.lock"
        packages = tomllib.loads(lockfile.read_text())["package"]
        (version,) = (p["version"] for p in packages if p["name"] == "libephemeris-core")
        for request in (None, "", " \t", " LIBEPHEMERIS "):
            with self.subTest(request=request):
                actual = self.fresh(source, backend=request)
                self.assertEqual(actual["selected"], "leb")
                self.assertEqual(actual["version"], version)

    def test_default_planetary_fallback_and_explicit_leb_override(self):
        """Use only the bundled Base image, with no external kernels or network."""
        source = """
            import json
            from kerykeion import AstrologicalSubjectFactory
            from kerykeion.ephemeris_backend import backend

            def sun(year):
                subject = AstrologicalSubjectFactory.from_birth_data(
                    name='Offline coverage', year=year, month=6, day=1, hour=12,
                    minute=0, lng=0.0, lat=51.5, tz_str='UTC', online=False,
                    active_points=['Sun', 'Moon'], calculate_lunar_phase=False,
                )
                return subject.sun

            assert sun(2000).source == 'LEB'
            mode = backend.ephe.get_calc_mode()
            if mode == 'auto':
                for year in (1800, 2200):
                    point = sun(year)
                    assert point.source == 'DE441-H1', point.source
                    assert point.precision_class == 'analytical', point.precision_class
                    assert point.source_reviewed is not True
            else:
                from kerykeion.schemas.exceptions import KerykeionException
                try:
                    sun(1800)
                except KerykeionException:
                    pass
                else:
                    raise AssertionError('Strict LEB must reject uncovered planets')
            print(json.dumps(mode))
        """
        with tempfile.TemporaryDirectory() as home:
            env = {"HOME": home, "USERPROFILE": home, "LIBEPHEMERIS_DATA_DIR": home,
                   "LIBEPHEMERIS_PRECISION": "base", "LIBEPHEMERIS_NETWORK_POLICY": "sealed"}
            self.assertEqual(self.fresh(source, extra=env), "auto")
            self.assertEqual(self.fresh(source, extra={**env, "KERYKEION_LEB_MODE": "leb"}), "leb")

    def test_planetary_fallback_preserves_offline_stars_centers_and_minor_bodies(self):
        """The bundled LEB service must not require a separate main SPK in Auto."""
        source = """
            import json
            from kerykeion import AstrologicalSubjectFactory
            from kerykeion.ephemeris_backend.backend import ephe

            def places():
                ephe.set_topo(12.5, 41.9, 100.0)
                return [ephe.fixstar2_ut('Sirius', 2451545.0, 32770),
                        ephe.calc_pctr(2451545.0, 4, 5, 258),
                        ephe.calc_ut(2451545.0, 15, 258)]

            def chart(perspective, points):
                return AstrologicalSubjectFactory.from_birth_data(
                    name='Base only', year=2000, month=1, day=1, hour=12, minute=0,
                    lng=12.5, lat=41.9, tz_str='UTC', online=False,
                    perspective_type=perspective, active_points=points, calculate_lunar_phase=False,
                )

            before = places()
            natal = chart('Apparent Geocentric', ['Sun', 'Venus', 'Chiron'])
            centered = chart('Selenocentric', ['Sun', 'Venus'])
            assert natal.chiron is not None and centered.venus is not None
            assert before == places()
            print(json.dumps([before, natal.chiron.model_dump(mode='json'), centered.venus.abs_pos]))
        """
        with tempfile.TemporaryDirectory() as home:
            env = {"HOME": home, "USERPROFILE": home, "LIBEPHEMERIS_DATA_DIR": home,
                   "LIBEPHEMERIS_PRECISION": "base", "LIBEPHEMERIS_NETWORK_POLICY": "sealed"}
            strict = self.fresh(source, extra={**env, "KERYKEION_LEB_MODE": "leb"})
            self.assertEqual(self.fresh(source, extra=env), strict)

    def test_calendar_method_retains_its_public_signature_and_docstring(self):
        # Public Python metadata belongs in the Python contract checks. The
        # native binding reads typed values rather than Python documentation.
        result = self.fresh(r"""
            import inspect
            import json
            from kerykeion.ephemeris_backend.backend import ephe
            instance_method = ephe.julday
            class_method = type(ephe).julday
            signature = str(inspect.signature(instance_method))
            class_signature = str(inspect.signature(class_method))
            assert signature == class_signature == '(year, month, day, hour=12.0, cal=1)'
            expected = (
                "Convert signed civil fields and decimal hours to a Julian day.\n"
                "The LibEphemeris import uses the proleptic Julian (0) or Gregorian (1)\n"
                "calendar. Defaults are noon and Gregorian. Out-of-range labels normalize.\n"
                "This conversion needs no open session. Invalid flags and nonfinite hours\n"
                "raise ValueError."
            )
            assert instance_method.__doc__ == class_method.__doc__ == expected
            assert instance_method.__text_signature__ == class_method.__text_signature__
            assert isinstance(instance_method.__text_signature__, str)
            assert instance_method.__text_signature__.strip()
            # Exercise the documented normalization, not just the prose.
            ephe.close()
            assert instance_method(2001, 2, 29) == instance_method(2001, 3, 1, 12.0, 1)
            for invalid in ({'cal': 2}, {'hour': float('nan')}):
                try:
                    instance_method(2001, 3, 1, **invalid)
                except ValueError:
                    continue
                raise AssertionError(f'julday accepted {invalid}')
            print(json.dumps({'signature': signature, 'class_signature': class_signature,
                              'docstring_preserved': True, 'text_signature_preserved': True}))
        """, backend="libephemeris")
        self.assertEqual(result, {
            "signature": "(year, month, day, hour=12.0, cal=1)",
            "class_signature": "(year, month, day, hour=12.0, cal=1)",
            "docstring_preserved": True,
            "text_signature_preserved": True,
        })

    def test_missing_explicit_libephemeris_file_does_not_select_swiss(self):
        with tempfile.TemporaryDirectory(prefix="kerykeion-missing-leb-") as folder:
            missing = Path(folder) / "missing-explicit.leb2"
            result = self.fresh("""
                import json
                import os
                import sys
                from kerykeion.ephemeris_backend import backend
                assert backend.BACKEND_NAME == 'libephemeris'
                assert backend.ephe.selected_backend == 'leb'
                try:
                    backend.ephe.calc_ut(2451545.0, backend.ephe.SUN)
                except Exception as error:
                    # The SDK's I/O diagnostic does not include the filename.
                    # Preserve its category rather than adding consumer text.
                    assert type(error).__name__ == 'NativeCalculationError'
                    assert error.args[0] == 'io_error'
                    assert not isinstance(error, NotImplementedError)
                else:
                    raise AssertionError('missing explicit LEB data must fail')
                assert backend.ephe.selected_backend == 'leb'
                assert backend.ephe.__name__ == 'libephemeris'
                assert 'swisseph' not in sys.modules
                print(json.dumps({'failed_explicit_data': True, 'selected': 'leb'}))
            """, extra={"KERYKEION_LEB_FILE": str(missing)})
        self.assertEqual(result, {"failed_explicit_data": True, "selected": "leb"})

    def test_libephemeris_path_setting_retains_native_selection_without_swiss(self):
        with tempfile.TemporaryDirectory(prefix="kerykeion-ephe-path-") as folder:
            missing = str(Path(folder) / "not-opened-by-the-setter")
            result = self.fresh("""
                import json
                import os
                from kerykeion.ephemeris_backend import backend
                path = os.environ['OWNED_NATIVE_PATH']
                backend.ephe.set_ephe_path(path)
                assert backend.ephe.selected_backend == 'leb'
                assert backend.ephe.ephe_path == path
                backend.ephe.set_ephe_path(None)
                assert backend.ephe.selected_backend == 'leb'
                assert backend.ephe.julday(2000, 1, 1, 12.0) == 2451545.0
                print(json.dumps({'path_setting_stayed_native': True}))
            """, extra={"OWNED_NATIVE_PATH": missing})
        self.assertEqual(result, {"path_setting_stayed_native": True})

    def test_all_native_modes_are_admitted_without_loading_their_images(self):
        source = """
            import json
            import os
            from kerykeion.ephemeris_backend import backend
            backend.ephe.set_ephe_path(os.environ['OWNED_NATIVE_PATH'])
            backend.ephe.set_jpl_file('not-opened-by-this-configuration-test.bsp')
            assert backend.ephe.selected_backend == 'leb'
            assert backend.ephe.get_calc_mode() == os.environ['KERYKEION_LEB_MODE']
            backend.ephe.close()
            backend.ephe.reopen()
            assert backend.ephe.get_calc_mode() == os.environ['KERYKEION_LEB_MODE']
            assert backend.ephe.ephe_path == os.environ['OWNED_NATIVE_PATH']
            print(json.dumps({'mode': backend.ephe.get_calc_mode()}))
        """
        with tempfile.TemporaryDirectory(prefix="kerykeion-native-mode-") as folder:
            missing = str(Path(folder) / "not-opened-before-a-data-request")
            for mode in ("leb", "auto", "skyfield", "horizons"):
                with self.subTest(mode=mode):
                    result = self.fresh(source, extra={
                        "KERYKEION_LEB_MODE": mode, "OWNED_NATIVE_PATH": missing,
                    })
                    self.assertEqual(result, {"mode": mode})

    def test_subject_provenance_matches_its_actual_native_coverage(self):
        result = self.fresh("""
            import json
            from kerykeion import AstrologicalSubjectFactory
            from kerykeion.ephemeris_backend import backend
            subject = AstrologicalSubjectFactory.from_birth_data(
                name='Native provenance', year=2000, month=1, day=1,
                hour=12, minute=0, lng=0.0, lat=51.5, tz_str='UTC',
                online=False, active_points=['Sun', 'Moon'],
            )
            for name, body in [('sun', 0), ('moon', 1)]:
                point = getattr(subject, name)
                coverage = backend.ephe.get_body_coverage(body, subject.julian_day)
                assert coverage is not None
                assert point.source == 'LEB'
                assert point.precision_class == coverage['precision_class']
                assert point.ephemeris_coverage_start_jd == coverage['jd_start']
                assert point.ephemeris_coverage_end_jd == coverage['jd_end']
                assert point.source_reviewed == coverage['reviewed']
                assert {'source', 'precision_class', 'ephemeris_coverage_start_jd',
                        'ephemeris_coverage_end_jd', 'source_reviewed'} <= point.model_fields_set
            for name in ['descendant', 'imum_coeli']:
                point = getattr(subject, name)
                assert point.source == 'Derived'
                assert {'precision_class', 'ephemeris_coverage_start_jd',
                        'ephemeris_coverage_end_jd', 'source_reviewed'} <= point.model_fields_set
            print(json.dumps({'native_provenance_retained': True}))
        """)
        self.assertEqual(result, {"native_provenance_retained": True})

    def test_sdk_coefficient_groups_and_explicit_consumer_file_stay_distinct(self):
        # Native v4 selects these published sibling partitions. A retired
        # uranians companion, if installed, is not part of its coefficient set.
        configured = os.environ.get("KERYKEION_TEST_LEB_PRIMARY")
        primary = Path(configured) if configured is not None else Path.home() / ".libephemeris/leb/base_core.leb2"
        self.assertTrue(primary.name.endswith("_core.leb2"))
        prefix = primary.name.removesuffix("_core.leb2")
        expected = [str(primary.with_name(prefix + "_" + group + ".leb2"))
                    for group in ("core", "asteroids", "exotics", "apogee")]
        missing = [name for name in expected if not Path(name).is_file()]
        if missing and configured is None:
            self.skipTest(f"External LibEphemeris coefficient groups unavailable: {', '.join(missing)}")
        self.assertFalse(missing, f"Configured LibEphemeris coefficient groups not found: {missing}")
        source = """
            import json
            import os
            from kerykeion.ephemeris_backend import backend
            words, flags = backend.ephe.calc_ut(2451545.0, int(os.environ['OWNED_BODY']), 258)
            assert len(words) == 6 and all(type(word) is float for word in words)
            assert type(flags) is int
            inventory = backend.ephe.get_leb_inventory()
            assert inventory['ready'] and inventory['error'] is None
            assert set(inventory['files']) == set(json.loads(os.environ['OWNED_EXPECTED_FILES']))
            print(json.dumps({'files': len(inventory['files'])}))
        """
        sdk = self.fresh(source, extra={
            "LIBEPHEMERIS_LEB": str(primary), "OWNED_BODY": "17",
            "OWNED_EXPECTED_FILES": json.dumps(expected),
        })
        consumer = self.fresh(source, extra={
            "KERYKEION_LEB_FILE": str(primary), "OWNED_BODY": "0",
            "OWNED_EXPECTED_FILES": json.dumps([str(primary)]),
        })
        self.assertEqual((sdk, consumer), ({"files": 4}, {"files": 1}))

    def test_explicit_swiss_selection_is_transactional_and_feature_checked(self):
        result = self.fresh("""
            import json
            from kerykeion import _native
            from kerykeion.ephemeris_backend import backend
            compiled = hasattr(_native, 'NativeSwissSession')
            assert backend.ephe.selected_backend == 'leb'
            for method in (backend.ephe.select_swiss, backend.ephe.select_analytical):
                if compiled:
                    method()
                    assert backend.ephe.__name__ == 'swisseph'
                    assert backend.ephe.julday(2000, 1, 1, 12.0) == 2451545.0
                else:
                    try:
                        method()
                    except RuntimeError as error:
                        assert str(error) == 'native Swiss backend is unavailable in this build'
                    else:
                        raise AssertionError('unbuilt Swiss selection must fail')
                    assert backend.ephe.selected_backend == 'leb'
                    assert backend.ephe.__name__ == 'libephemeris'
            print(json.dumps({'swiss_compiled': compiled, 'explicit_contract': True}))
        """)
        self.assertIs(result["explicit_contract"], True)

    def test_explicit_swiss_import_never_falls_back_to_libephemeris(self):
        available = self.fresh("""
            import json
            from kerykeion import _native
            print(json.dumps({'compiled': hasattr(_native, 'NativeSwissSession')}))
        """)["compiled"]
        result = self.fresh("""
            import json
            try:
                from kerykeion.ephemeris_backend import backend
            except RuntimeError as error:
                assert str(error) == 'native Swiss backend is unavailable in this build'
                print(json.dumps({'available': False}))
            else:
                assert backend.BACKEND_NAME == 'swisseph'
                assert backend.ephe.selected_backend == 'swiss'
                assert backend.ephe.__name__ == 'swisseph'
                print(json.dumps({'available': True}))
        """, backend="swisseph")
        self.assertEqual(result, {"available": available})


if __name__ == "__main__":
    unittest.main()
