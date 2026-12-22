"""Compare GeoNames behavior using a loopback HTTP server and a verified export.

Standalone runs retain the 6.0.3 reference. The installed controller explicitly
selects its own pinned release and supplies its matching source and interpreter.
Only Kerykeion results, cache expiry rules and request parameters are compared.
Third-party sessions, transport exceptions and cache formats are not API.
"""

import hashlib
import importlib
import json
import os
import subprocess
import sys
import tempfile
import threading
import unittest
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import parse_qs, urlsplit

ROOT = Path(__file__).resolve().parents[2]

PIN = "f7608a1dee404afc16a440e4bf565eeeec46bcbd"
SOURCE_REPOSITORY = Path(os.environ.get("KERYKEION_SOURCE_REPOSITORY", ROOT.parent / "kerykeion"))
SOURCE_PYTHON = Path(os.environ.get(
    "KERYKEION_SOURCE_PYTHON",
    ROOT / "target/rust-core/oracle/bin/python",
))


def source_revision(current_pin):
    """Never infer a release from the directory name or accept a moving Git ref."""
    requested = os.environ.get("KERYKEION_TEST_GEONAMES_SOURCE_PIN", PIN)
    if requested == PIN:
        return PIN
    if requested != current_pin:
        raise ValueError("Source pin differs")
    if not os.environ.get("KERYKEION_SOURCE_ROOT") or not os.environ.get("KERYKEION_SOURCE_PYTHON"):
        raise ValueError("Installed GeoNames comparison requires explicit source and interpreter paths")
    return requested


def source_snapshot():
    """Select the admitted extraction, never execute the moving Git checkout."""
    staged = ROOT / "target/rust-core/source-f7608a1"
    snapshot = Path(os.environ.get("KERYKEION_SOURCE_ROOT", staged))
    if (snapshot / ".git").exists() or snapshot.resolve() == SOURCE_REPOSITORY.resolve():
        raise ValueError("provide the pinned Source extraction separately from its repository")
    return snapshot.resolve(strict=True)


def snapshot_for_role(role):
    """Import each implementation only in its own isolated interpreter.

    The shared existing verifier admits every Source Python file before and
    after the observation. Candidate admission retains the installed loader's
    prefix/hash boundary; no Source module or dependency is imported there.
    """
    if role == "source":
        sys.path.insert(0, str(ROOT))
        from tools.rust_core.differential import PIN as verified_pin
        from tools.rust_core.differential import verify_source
        revision = source_revision(verified_pin)
        snapshot = source_snapshot()
        verify_source(snapshot, SOURCE_REPOSITORY, revision=revision)
        sys.path.insert(0, str(snapshot))
    module = importlib.import_module("kerykeion.geonames.fetcher")
    origin = Path(module.__file__).resolve(strict=True)
    if role == "source":
        if not origin.is_relative_to(snapshot):
            raise ValueError("Source imported outside its admitted extraction")
        try:
            return collect_snapshot(module.FetchGeonames)
        finally:
            verify_source(snapshot, SOURCE_REPOSITORY, revision=revision)
    if origin.is_relative_to(source_snapshot()):
        raise ValueError("candidate imported Source")
    installed = os.environ.get("KERYKEION_TEST_INSTALLED_PREFIX")
    if installed:
        prefix = Path(installed).resolve(strict=True)
        native = importlib.import_module("kerykeion._native")
        native_path = Path(native.__file__).resolve(strict=True)
        if (Path(sys.prefix).resolve() != prefix or not origin.is_relative_to(prefix)
                or native_path.parent != origin.parent.parent):
            raise ValueError("candidate imported outside its installed prefix")
        expected = os.environ.get("KERYKEION_TEST_NATIVE_SHA256")
        if not expected or hashlib.sha256(native_path.read_bytes()).hexdigest() != expected:
            raise ValueError("candidate native identity differs")
    values = collect_snapshot(module.FetchGeonames)
    if any(name in sys.modules for name in ("requests", "requests_cache")):
        raise AssertionError("candidate must not import Source HTTP dependencies")
    return values


class Peer:
    def __init__(self, city=None, timezone=None, status=200, invalid_json=False):
        self.city = city if city is not None else {"geonames": [{
            "name": "Montichiari", "lat": "45.4131", "lng": "10.3979", "countryCode": "IT"
        }]}
        self.timezone = timezone if timezone is not None else {"timezoneId": "Europe/Rome"}
        self.rows = []
        peer = self

        class Handler(BaseHTTPRequestHandler):
            def do_GET(self):
                url = urlsplit(self.path)
                peer.rows.append((url.path, parse_qs(url.query)))
                payload = peer.timezone if url.path == "/timezoneJSON" else peer.city
                data = b"{invalid" if invalid_json else json.dumps(payload).encode()
                self.send_response(status)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(data)))
                self.end_headers()
                self.wfile.write(data)

            def log_message(self, *args):
                pass

        self.server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.thread = threading.Thread(target=self.server.serve_forever, daemon=True)

    def __enter__(self):
        self.thread.start()
        self.base = f"http://127.0.0.1:{self.server.server_port}"
        return self

    def __exit__(self, *args):
        self.server.shutdown()
        self.server.server_close()
        self.thread.join()

    def client(self, factory, root, days=30):
        client = factory("München & Roma", "IT", username="owned-user", cache_name=root, cache_expire_after_days=days)
        client.base_url = self.base + "/searchJSON"
        client.timezone_url = self.base + "/timezoneJSON"
        return client


def collect_snapshot(factory):
    """Observe the original 21 fixture cases once for one implementation.

    All transport peers bind loopback, clients use explicit independent cache
    roots, and unexpected errors remain visible to the corresponding methods.
    Only application values, ordering and request parameters cross processes.
    """
    answers = {}

    def observe(key, action, *, days=30, rebuild=False, **peer_args):
        try:
            with tempfile.TemporaryDirectory() as temp, Peer(**peer_args) as peer:
                root = Path(temp) / "cache"
                with peer.client(factory, root, days) as client:
                    first = client.get_serialized_data() if rebuild else None
                    if not rebuild:
                        answers[key] = {"value": action(client, peer)}
                if rebuild:
                    with peer.client(factory, root, days) as client:
                        second = client.get_serialized_data()
                    answers[key] = {"value": (first, second, len(peer.rows))}
        # Retain all fixture outcomes; each method rejects unexpected exceptions.
        except Exception as error:  # noqa: BLE001
            answers[key] = {"error_class": type(error).__name__}

    def serialized(client, peer):
        first = client.get_serialized_data()
        second = client.get_serialized_data()
        return first, list(first), second, peer.rows

    observe("serialized", serialized)
    observe("coordinates", lambda client, peer: (
        client.get_timezone_for_coordinates(0, 180.0),
        client.get_timezone_for_coordinates("0", "180.0"), peer.rows,
    ))
    for code in (10, 13, 15, 18, 19, 20, 22):
        observe(f"negative:{code}", lambda client, peer: (
            client.get_serialized_data(), client.get_serialized_data(), len(peer.rows),
        ), city={"status": {"value": code, "message": "owned"}})
    for index, city in enumerate(({}, {"geonames": []}, {"geonames": [{"name": "x"}]}, [])):
        observe(f"city:{index}", lambda client, peer: client.get_serialized_data(), city=city)
    for index, timezone in enumerate(({}, {"timezoneId": ""}, {"status": {"value": 15}})):
        observe(f"timezone:{index}", lambda client, peer: client.get_serialized_data(), timezone=timezone)
    observe("http_failure", lambda client, peer: client.get_serialized_data(), status=503)
    observe("invalid_json", lambda client, peer: client.get_serialized_data(), invalid_json=True)
    for days in (-1, 0, 1):
        observe(f"ttl:{days}", None, days=days, rebuild=True)
    return answers


class GeoNamesS1(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        sys.path.insert(0, str(ROOT / "tests/python_compatibility"))
        from compatibility_paths import real_backend

        cls.snapshots = []
        for role, python in (("source", SOURCE_PYTHON), ("candidate", Path(sys.executable))):
            environment = dict(os.environ, PYTHONDONTWRITEBYTECODE="1", KERYKEION_BACKEND=real_backend())
            environment.pop("PYTHONPATH", None)
            with tempfile.TemporaryDirectory(prefix=f"geonames-{role}-") as home:
                environment.update(HOME=home, XDG_CONFIG_HOME=home, KERYKEION_EPHE_PATH="")
                result = subprocess.run(
                    [str(python), "-I", "-B", str(Path(__file__).resolve()), "--snapshot", role],
                    cwd=home, env=environment, capture_output=True, text=True, timeout=180, check=False,
                )
            if result.returncode:
                raise RuntimeError(f"{role} GeoNames snapshot failed (exit {result.returncode})")
            cls.snapshots.append(json.loads(result.stdout))
        if cls.snapshots[0].keys() != cls.snapshots[1].keys():
            raise AssertionError("Source/candidate fixture case sets differ")

    def pair(self, key, *, tuple_result=False):
        outputs = [snapshot[key] for snapshot in self.snapshots]
        for output in outputs:
            self.assertNotIn("error_class", output, key)
        self.assertEqual(outputs[0], outputs[1])
        value = outputs[1]["value"]
        return tuple(value) if tuple_result else value

    def test_serialized_fields_order_parameters_and_native_cache(self):
        first, order, second, rows = self.pair("serialized", tuple_result=True)
        self.assertEqual(order, ["timezonestr", "from_tz_cache", "name", "lat", "lng", "countryCode", "from_country_cache"])
        self.assertFalse(first["from_country_cache"])
        self.assertTrue(second["from_country_cache"])
        self.assertTrue(second["from_tz_cache"])
        self.assertEqual(len(rows), 2)
        self.assertEqual(rows[0][1]["featureClass"], ["A", "P"])
        self.assertEqual(rows[0][1]["q"], ["München & Roma"])

    def test_direct_coordinates_do_not_search_and_reuse_cache(self):
        self.pair("coordinates")

    def test_transient_auth_and_stable_negative_cache_rules(self):
        for code in (10, 13, 15, 18, 19, 20, 22):
            with self.subTest(code=code):
                result = self.pair(f"negative:{code}", tuple_result=True)
                self.assertEqual(result, ({}, {}, 1 if code == 15 else 2))

    def test_missing_malformed_and_empty_timezone_payloads(self):
        for index, city in enumerate(({}, {"geonames": []}, {"geonames": [{"name": "x"}]}, [])):
            with self.subTest(city=city):
                self.pair(f"city:{index}")
        for index, timezone in enumerate(({}, {"timezoneId": ""}, {"status": {"value": 15}})):
            with self.subTest(timezone=timezone):
                self.pair(f"timezone:{index}")

    def test_http_failure_and_invalid_json_return_empty_data(self):
        self.pair("http_failure")
        self.pair("invalid_json")

    def test_zero_ttl_and_rebuilt_client(self):
        for days in (-1, 0, 1):
            with self.subTest(days=days):
                answer = self.pair(f"ttl:{days}", tuple_result=True)
                self.assertEqual(answer[2], 4 if days <= 0 else 2)


if __name__ == "__main__":
    if len(sys.argv) == 3 and sys.argv[1] == "--snapshot" and sys.argv[2] in ("source", "candidate"):
        print(json.dumps(snapshot_for_role(sys.argv[2]), ensure_ascii=False))
    else:
        unittest.main()
