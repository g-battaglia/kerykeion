"""Actual public subject-point provenance and returned-model mutation.

The retired fixture observed private producer callbacks, model setter timing and
GC. Preserve its public fields through real factory results against the matched
Source engine, without recreating those private object protocols. Astronomical
positions are never included in the child observation or a persisted oracle.
"""
from __future__ import annotations

import contextlib
import hashlib
import importlib
import io
import json
import os
from pathlib import Path
import struct
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from compatibility_paths import SOURCE_PYTHON, SOURCE_REPOSITORY, SOURCE_ROOT, real_backend, select_real_backend
from installed_differential import snapshot_package_root

ROOT = Path(__file__).resolve().parents[2]
FIELDS = ("source", "precision_class", "ephemeris_coverage_start_jd",
          "ephemeris_coverage_end_jd", "source_reviewed")
POINTS = ("sun", "moon", "mars")


def snapshot(*, candidate):
    """Calculate actual subjects; observe metadata and ordinary public mutation."""
    from kerykeion.astrological_subject.factory import AstrologicalSubjectFactory
    from kerykeion.ephemeris_backend import backend

    if candidate:
        select_real_backend(backend.ephe)

    def create():
        return AstrologicalSubjectFactory.from_birth_data(
            name="Public provenance", year=2000, month=1, day=3, hour=12,
            minute=34, seconds=17, city="Manual", nation="XX", lng=0.0,
            lat=45.0, tz_str="UTC", online=False,
            active_points=["Sun", "Moon", "Mars"], calculate_lunar_phase=False,
        )

    def metadata(subject):
        result = {}
        for name in POINTS:
            point = getattr(subject, name)
            result[name] = {
                "type": type(point).__module__ + "." + type(point).__qualname__,
                "values": {field: getattr(point, field) for field in FIELDS},
                "value_types": {field: type(getattr(point, field)).__name__ for field in FIELDS},
                # Bounds are resource metadata, not stored astronomical vectors.
                # Keep float words transient so equality cannot hide signed zero
                # or a boolean/integer substitution in a primitive field.
                "float_words": {field: struct.pack(">d", getattr(point, field)).hex()
                                for field in FIELDS if type(getattr(point, field)) is float},
                "fields_set": sorted(point.model_fields_set),
            }
        return result

    subject = create()
    initial = metadata(subject)
    # Returned Pydantic records remain caller-owned. No setter is installed into
    # production, and no callback/private-stage timing is asserted here.
    position = subject.sun.abs_pos
    subject.sun.source = "caller-source"
    subject.moon.precision_class = "caller-grade"
    subject.mars.source_reviewed = False
    assert subject.sun.abs_pos == position, "metadata mutation changed a position"
    mutated = metadata(subject)
    serialized = {
        name: {field: getattr(subject, name).model_dump()[field] for field in FIELDS}
        for name in POINTS
    }
    fresh = metadata(create())
    files = []
    if backend.BACKEND_NAME == "libephemeris":
        # The source SDK exposes inventory records; the native facade exposes paths.
        inventory = backend.ephe.get_leb_inventory()["files"]
        files = inventory if candidate else [entry["path"] for entry in inventory]
    return {"initial": initial, "mutated": mutated, "serialized": serialized,
            "fresh": fresh, "engine": backend.BACKEND_NAME, "files": files}


class PublicSubjectProvenanceContractTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        sys.path.insert(0, str(ROOT))
        from tools.rust_core.differential import run_children

        # Only Kerykeion 7 interprets KERYKEION_LEB_FILE as a single-image
        # override. For SDK parity, give both runtimes the same selected file
        # through their shared setting, including companion-group discovery.
        env = dict(os.environ)
        cls.single = None
        candidate = [sys.executable, "-B", str(Path(__file__).resolve()), "--snapshot"]
        if real_backend() == "libephemeris" and env.get("KERYKEION_LEB_FILE"):
            direct = run_children({"candidate": candidate}, env, parallel=False)
            cls.single = json.loads(direct["candidate"])
            env["LIBEPHEMERIS_LEB"] = env.pop("KERYKEION_LEB_FILE")
        outputs = run_children({
            "source": [str(SOURCE_PYTHON), "-B", str(Path(__file__).resolve()),
                       "--snapshot", str(SOURCE_ROOT)],
            "candidate": candidate,
        }, env, parallel=False)
        cls.reference, cls.actual = (json.loads(outputs[name]) for name in ("source", "candidate"))

    def test_sdk_inventory_matches_and_direct_file_stays_unverified(self):
        self.assertEqual(self.reference["files"], self.actual["files"])
        if self.single is None:
            return
        image = str(Path(os.environ["KERYKEION_LEB_FILE"]).resolve(strict=True))
        self.assertIn(image, self.actual["files"])
        self.assertEqual(self.single["files"], [image])
        self.assertEqual(self.single["fresh"], self.single["initial"])
        for name in POINTS:
            with self.subTest(point=name):
                direct = self.single["initial"][name]
                sdk = self.reference["initial"][name]
                self.assertEqual(direct["fields_set"], sdk["fields_set"])
                self.assertEqual(direct["value_types"], sdk["value_types"])
                self.assertEqual(direct["float_words"], sdk["float_words"])
                self.assertEqual(direct["values"]["source"], sdk["values"]["source"])
                self.assertEqual(direct["values"]["precision_class"], "unverified-local")
                self.assertIs(direct["values"]["source_reviewed"], False)

    def test_actual_point_provenance_types_fields_and_field_sets_match_source(self):
        self.assertEqual(self.reference["engine"], real_backend())
        self.assertEqual(self.actual["engine"], real_backend())
        for name in POINTS:
            with self.subTest(point=name):
                expected = self.reference["initial"][name]
                self.assertEqual(expected, self.actual["initial"][name])
                self.assertEqual(tuple(expected["values"]), FIELDS)
                self.assertTrue(expected["type"].endswith(".KerykeionPointModel"))
                if real_backend() == "libephemeris":
                    self.assertIsInstance(expected["values"]["source"], str)
                    self.assertTrue(expected["values"]["source"])
                else:
                    self.assertTrue(all(value is None for value in expected["values"].values()))

    def test_returned_metadata_mutation_serializes_and_does_not_leak_into_fresh_subject(self):
        self.assertEqual(self.reference["mutated"], self.actual["mutated"])
        self.assertEqual(self.reference["serialized"], self.actual["serialized"])
        outputs = [self.reference, self.actual]
        if self.single is not None:
            outputs.append(self.single)
        for output in outputs:
            self.assertEqual(output["mutated"]["sun"]["values"]["source"], "caller-source")
            self.assertEqual(output["serialized"]["moon"]["precision_class"], "caller-grade")
            self.assertIs(output["serialized"]["mars"]["source_reviewed"], False)
            self.assertEqual(output["fresh"], output["initial"])


if __name__ == "__main__":
    if len(sys.argv) > 1 and sys.argv[1] == "--snapshot":
        sys.path.insert(0, str(ROOT))
        from tools.rust_core.differential import verify_source

        is_source = len(sys.argv) > 2
        if is_source:
            verify_source(Path(sys.argv[2]), SOURCE_REPOSITORY)
            sys.path.insert(0, sys.argv[2])
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            import kerykeion
            package = Path(sys.argv[2]) if is_source else snapshot_package_root(ROOT)
            assert Path(kerykeion.__file__).resolve().is_relative_to(package.resolve())
            if is_source:
                admission = json.loads(Path(os.environ["KERYKEION_TEST_SDK_ADMISSION"]).read_text())["source_backend"]
                assert admission["backend"] == real_backend()
                sdk = importlib.import_module("libephemeris._core" if real_backend() == "libephemeris" else "swisseph")
                image = Path(sdk.__file__).resolve(strict=True)
                assert image.is_relative_to(Path(sys.prefix).resolve())
                assert hashlib.sha256(image.read_bytes()).hexdigest() == admission["native_sha256"]
            value = snapshot(candidate=not is_source)
            if not is_source:
                assert not any(name in sys.modules for name in ("libephemeris", "swisseph", "skyfield"))
        if is_source:
            verify_source(Path(sys.argv[2]), SOURCE_REPOSITORY)
        print(json.dumps(value))
    else:
        unittest.main()
