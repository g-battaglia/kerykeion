"""Live public timezone configuration across repeated subject factory calls.

Only input TZif files are copied. Full public models are compared in memory
against pinned Source; no calculated values or reference vectors are saved.
"""

import contextlib
import io
import json
import os
from pathlib import Path
import shutil
import sys
import tempfile
import unittest
import zoneinfo

sys.path.insert(0, str(Path(__file__).resolve().parent))
from installed_charts_support import differential, observe


def snapshot():
    from kerykeion.astrological_subject.factory import AstrologicalSubjectFactory

    original = zoneinfo.TZPATH
    host = next(Path(path) for path in original if Path(path, "Europe/Rome").is_file())
    results = {}
    try:
        with tempfile.TemporaryDirectory() as temporary:
            first, second = [Path(temporary, name) for name in ("first", "second")]
            for folder, source in ((first, "UTC"), (second, "Europe/Rome")):
                (folder / "Test").mkdir(parents=True)
                shutil.copyfile(host / source, folder / "Test/Zone")

            def create(label, paths):
                zoneinfo.reset_tzpath(paths)
                # The public cache API makes the selected inputs identical on
                # both sides. Internal ZoneInfo cache identity is outside the typed compatibility contract.
                zoneinfo.ZoneInfo.clear_cache()
                result = observe(lambda: AstrologicalSubjectFactory.from_birth_data(
                    name="Live timezone", year=2000, month=1, day=3,
                    hour=12, minute=34, seconds=17, city="Manual", nation="XX",
                    lng=12.5, lat=41.9, tz_str="Test/Zone", online=False,
                    active_points=["Sun", "Moon", "Ascendant"],
                ))
                assert "value" in result, label + " did not construct a subject"
                results[label] = result

            create("initial", [str(first), str(second)])
            create("repeated", [str(first), str(second)])
            create("reordered", [str(second), str(first)])
            create("path-restricted", [str(first)])
            # Replace the selected rules at the same path, then remove the
            # higher-precedence file so the next call must select the fallback.
            shutil.copyfile(host / "Europe/Rome", first / "Test/Zone")
            create("replaced", [str(first), str(second)])
            (first / "Test/Zone").unlink()
            create("fallback", [str(first), str(second)])
    finally:
        zoneinfo.reset_tzpath(original)
        zoneinfo.ZoneInfo.clear_cache()
    assert results["initial"] == results["repeated"] == results["path-restricted"]
    assert results["initial"] != results["reordered"]
    assert results["reordered"] == results["replaced"] == results["fallback"]
    return results


class PublicTimezoneConfigurationTests(unittest.TestCase):
    def test_live_paths_and_replaced_rules_match_source(self):
        differential(self, Path(__file__).resolve())


if __name__ == "__main__":
    if len(sys.argv) == 3 and sys.argv[1] == "--snapshot":
        sys.path.insert(0, sys.argv[2])
        # Only v7 understands the direct image override. Select the same SDK
        # discovery path in both isolated children before importing either facade.
        image = os.environ.get("KERYKEION_LEB_FILE")
        if os.environ.get("KERYKEION_BACKEND") == "libephemeris" and image:
            os.environ["LIBEPHEMERIS_LEB"] = os.environ.pop("KERYKEION_LEB_FILE")
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            from kerykeion.ephemeris_backend import backend

            value = snapshot()
            if backend.BACKEND_NAME == "libephemeris":
                files = backend.ephe.get_leb_inventory()["files"]
                # The SDK returns records; the native facade returns paths.
                paths = [item["path"] if isinstance(item, dict) else item for item in files]
                if image:
                    assert str(Path(image).resolve(strict=True)) in paths
                value["ephemeris_files"] = paths
        print(json.dumps(value, ensure_ascii=False))
    else:
        unittest.main()
