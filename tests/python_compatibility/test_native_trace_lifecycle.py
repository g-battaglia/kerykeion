"""Typed native trace capability and documented caller cleanup callbacks."""
from concurrent.futures import ThreadPoolExecutor
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
from types import SimpleNamespace
import unittest
from unittest.mock import patch

from compatibility_paths import LEB_FILE, real_backend, select_real_backend
from failures import expect_public_failure
from kerykeion.astrological_subject import factory
from kerykeion.ephemeris_backend import backend


class TraceCancellation(BaseException):
    """A caller callback may cancel without an ordinary exception wrapper."""


class OpaqueToken:
    """The extension token is passed through without runtime token emulation."""

    def __int__(self):
        raise AssertionError("a caller token must not be converted")

    @property
    def var(self):
        raise AssertionError("a caller token has no ContextVar protocol")


class TraceLifecycleTests(unittest.TestCase):
    def setUp(self):
        select_real_backend(backend.ephe)

    def tearDown(self):
        select_real_backend(backend.ephe)

    def test_swiss_has_no_fabricated_trace_channel(self):
        if real_backend() == "libephemeris":
            with backend.ephemeris_trace() as token:
                self.assertIs(type(token), int)
                backend.ephe.calc_ut(2451545.0, backend.ephe.SUN)
                self.assertEqual(backend.ephe.get_trace_results(), {0: "LEB"})
            self.assertEqual(backend.ephe.get_trace_results(), {})
            return
        for name, arguments in (("start_tracing", ()), ("get_trace_results", ()),
                                ("reset_tracing", (1,))):
            with self.subTest(method=name):
                with expect_public_failure(self, AttributeError):
                    getattr(backend.ephe, name)(*arguments)
        with backend.ephemeris_trace() as token:
            self.assertIsNone(token)
        self.assertEqual(backend.ephe.selected_backend, "swiss")

    def test_closed_refusal_precedes_missing_trace_capability(self):
        backend.ephe.close()
        for name, arguments in (("start_tracing", ()), ("get_trace_results", ()),
                                ("reset_tracing", (1,))):
            with self.subTest(method=name):
                with self.assertRaises(backend.EpheSessionClosedError):
                    getattr(backend.ephe, name)(*arguments)
        with self.assertRaises(backend.EpheSessionClosedError):
            with backend.ephemeris_trace():
                self.fail("a closed handle entered a trace context")
        self.assertTrue(backend.ephe.is_closed)

    def contexts(self):
        return (backend.ephemeris_trace, factory.ephemeris_trace)

    def test_original_opaque_token_reaches_the_public_reset_once(self):
        for context in self.contexts():
            with self.subTest(context=context.__module__):
                token, calls = OpaqueToken(), []
                provider = SimpleNamespace(
                    start_tracing=lambda: calls.append("start") or token,
                    reset_tracing=lambda value: calls.append(("reset", value is token)),
                )
                with (patch.object(backend, "ephe", provider),
                      patch.object(factory, "BACKEND_NAME", "libephemeris")):
                    with context() as actual:
                        self.assertIs(actual, token)
                        calls.append("body")
                self.assertEqual(calls, ["start", "body", ("reset", True)])

    def test_none_and_missing_start_skip_cleanup(self):
        for context in self.contexts():
            for missing in (False, True):
                with self.subTest(context=context.__module__, missing=missing):
                    def start():
                        if missing:
                            raise AttributeError("caller channel unavailable")
                        return None
                    provider = SimpleNamespace(start_tracing=start)
                    with (patch.object(backend, "ephe", provider),
                          patch.object(factory, "BACKEND_NAME", "libephemeris")):
                        with context() as token:
                            self.assertIsNone(token)

    def test_acquisition_error_preserves_original_object(self):
        failure = LookupError("caller trace acquisition failed")
        def start():
            raise failure
        provider = SimpleNamespace(start_tracing=start)
        for context in self.contexts():
            with self.subTest(context=context.__module__):
                with (patch.object(backend, "ephe", provider),
                      patch.object(factory, "BACKEND_NAME", "libephemeris")):
                    with self.assertRaises(LookupError) as caught:
                        with context():
                            self.fail("failed trace acquisition entered the body")
                    self.assertIs(caught.exception, failure)

    def test_ordinary_cleanup_does_not_replace_the_body_error(self):
        for context in self.contexts():
            with self.subTest(context=context.__module__):
                body = ValueError("application trace body failed")
                cleanup = LookupError("caller trace reset failed")
                token = OpaqueToken()
                def reset(value):
                    self.assertIs(value, token)
                    raise cleanup
                provider = SimpleNamespace(start_tracing=lambda: token, reset_tracing=reset)
                with (patch.object(backend, "ephe", provider),
                      patch.object(factory, "BACKEND_NAME", "libephemeris")):
                    with self.assertRaises(ValueError) as caught:
                        with context():
                            raise body
                self.assertIs(caught.exception, body)

    def test_cleanup_cancellation_preserves_original_object(self):
        for context in self.contexts():
            with self.subTest(context=context.__module__):
                body = ValueError("application trace body failed")
                cleanup = TraceCancellation("caller trace reset cancelled")
                def reset(token):
                    raise cleanup
                provider = SimpleNamespace(start_tracing=OpaqueToken, reset_tracing=reset)
                with (patch.object(backend, "ephe", provider),
                      patch.object(factory, "BACKEND_NAME", "libephemeris")):
                    with self.assertRaises(TraceCancellation) as caught:
                        with context():
                            raise body
                self.assertIs(caught.exception, cleanup)

    def test_factory_swiss_gate_does_not_acquire_a_provider(self):
        with (patch.object(backend, "ephe", object()),
              patch.object(factory, "BACKEND_NAME", "swisseph")):
            with factory.ephemeris_trace() as token:
                self.assertIsNone(token)

    def test_sealed_leb_trace_and_owner_are_independent_between_processes(self):
        from kerykeion import _native

        code = """
import sys
import time
from pathlib import Path

from kerykeion import _native
from kerykeion.ephemeris_backend import backend

directory, native, body, image = sys.argv[1:]
assert Path(_native.__file__).resolve() == Path(native).resolve()
directory, body = Path(directory), int(body)
ephe = backend.ephe
ephe.select_leb(image)
identity = ephe.data_identity()
assert identity["source"] == "leb" and identity["source_is_requested"]
token = ephe.start_tracing()
expected = {body: "LEB"}
baseline = ephe.calc_ut(2451545.0, body)
assert len(baseline[0]) == 6
assert all(type(word) is float for word in baseline[0])
assert type(baseline[1]) is int
assert ephe.get_trace_results() == expected

def words(result):
    return tuple(value.hex() for value in result[0]), result[1]

def wait_for(path):
    deadline = time.monotonic() + 15
    while not path.exists():
        if time.monotonic() >= deadline:
            raise AssertionError("peer process did not reach the expected stage")
        time.sleep(0.01)

(directory / f"ready-{body}").touch()
wait_for(directory / f"ready-{1 - body}")
if body == 0:
    assert ephe.reset_tracing(token)
    ephe.close()
    (directory / "closed").touch()
    wait_for(directory / "checked")
    ephe.reopen()
    assert ephe.data_identity() == identity
    assert ephe.get_trace_results() == {}
    assert words(ephe.calc_ut(2451545.0, body)) == words(baseline)
else:
    wait_for(directory / "closed")
    assert ephe.data_identity() == identity
    assert ephe.get_trace_results() == expected
    assert words(ephe.calc_ut(2451545.0, body)) == words(baseline)
    ephe.calc_ut(2451546.0, body)
    assert ephe.get_trace_results() == expected
    assert ephe.reset_tracing(token)
    assert ephe.get_trace_results() == {}
    (directory / "checked").touch()
"""
        environment = dict(os.environ, KERYKEION_BACKEND="libephemeris", KERYKEION_LEB_MODE="leb",
                           LIBEPHEMERIS_NETWORK_POLICY="sealed")
        with TemporaryDirectory() as directory, ThreadPoolExecutor(max_workers=2) as pool:
            def child(body):
                return subprocess.run(
                    [sys.executable, "-I", "-B", "-c", code, directory, _native.__file__, str(body), str(LEB_FILE)],
                    env=environment, capture_output=True, text=True, timeout=45,
                )

            results = list(pool.map(child, (0, 1)))
        for body, result in enumerate(results):
            with self.subTest(body=body):
                self.assertEqual(result.returncode, 0, result.stderr)


if __name__ == "__main__":
    unittest.main()
