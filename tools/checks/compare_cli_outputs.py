#!/usr/bin/env python3
"""Compare pre/post consumer binaries on fixed CLI and complete SVG inputs.

Both executables must already be built; no build, download, producer write or
reference regeneration runs here. Inputs come from the existing frozen renderer
matrix and gallery manifests. Reports/artifacts stay in a new directory under
this checkout's ignored target/. Success proves self-equivalence, not scientific
acceptance, Python/model parity or manual visual review. Clock-dependent ``now``
is not a fixed input. Provide the actual read-only Swiss data path explicitly.
"""

import argparse
import itertools
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools/gallery"))
from generate_gallery import matrix_jobs


def compare_binaries(before, after, data, output):
    """Compare exit/stdout/stderr, emitted SVG bytes and stored profile bytes.

    ``status`` reflects current_exe(), so that pair uses one physical executable
    path with each binary staged sequentially. No output fields are stripped or
    numerically tolerated. Missing inputs, nonzero successful-path exits and
    mismatches fail explicitly. Matching artifacts need not be retained.
    """
    before, after, data = (Path(p).resolve() for p in (before, after, data))
    output = Path(output).resolve()
    if ROOT / "target" not in output.parents:
        raise ValueError("comparison output must be below this checkout's target/")
    if output.exists():
        raise ValueError("existing output directory refused")
    if not before.is_file() or not after.is_file() or not data.is_dir():
        raise ValueError("both binaries and the explicit data directory are required")
    output.mkdir(parents=True)
    home = output / "home"
    home.mkdir()
    env = os.environ.copy()
    for key in ("KERYKEION_BACKEND", "KERYKEION_LEB_MODE", "KERYKEION_CLI_FORMAT",
                "LIBEPHEMERIS_MODE", "LIBEPHEMERIS_DATA_DIR", "LIBEPHEMERIS_LEB",
                "LIBEPHEMERIS_PRECISION"):
        env.pop(key, None)
    env.update(HOME=str(home), XDG_CONFIG_HOME=str(home / "config"),
               KERYKEION_EPHE_PATH=str(data))
    svg = output / "comparison.svg"
    report = {"matrix": 0, "gallery_svg": 0, "cli": 0, "failures": [],
              "before": str(before), "after": str(after), "data": str(data),
              "meaning": "fixed-input self-equivalence only"}

    def run(binary, argv):
        result = subprocess.run([str(binary), *argv], cwd=output, env=env,
                                capture_output=True, timeout=120)
        payload = svg.read_bytes() if svg.exists() else None
        svg.unlink(missing_ok=True)
        return result.returncode, result.stdout, result.stderr, payload

    def pair(label, argv, kind, success=True):
        if argv and argv[0] == "status" and "--help" not in argv:
            staged = output / "compared-kerykeion"
            shutil.copy2(before, staged)
            left = run(staged, argv)
            shutil.copy2(after, staged)
            right = run(staged, argv)
        else:
            left, right = run(before, argv), run(after, argv)
        if left != right or success and left[0] != 0:
            report["failures"].append({"case": label, "same": left == right,
                                       "before_exit": left[0], "after_exit": right[0]})
            raise ValueError(f"output mismatch/failed input: {label}")
        report[kind] += 1

    try:
        defaults = json.loads((ROOT / "validation/references/reference-chart-settings/cases.json").read_text())
        pin = json.loads((ROOT / "validation/source/source-pin.json").read_text())
        inputs = output / "matrix-inputs"
        inputs.mkdir()
        _, cards = matrix_jobs({"colors": defaults["chart_colors"],
                                "celestial": defaults["celestial_points"],
                                "aspects": defaults["chart_aspects"]}, inputs, pin)
        for index, card in enumerate(cards):
            job = card["job"]
            argv = ["call", "ChartDrawer." + job["method"], "-f", "text"]
            for key, value in dict(chart_data=job["document"], **job["params"]).items():
                argv += ["--param", key + "=" + str(value)]
            pair(f"matrix-{index}", argv + ["-o", str(svg)], "matrix")
        for argv in [["--help"], ["--version"], ["info", "--help"],
                     ["subject", "--help"], ["call", "--help"], ["natal", "--help"],
                     ["synastry", "--help"], ["transit", "--help"], ["composite", "--help"],
                     ["progression", "--help"], ["return", "--help"], ["aspects", "--help"],
                     ["dominants", "--help"], ["tech", "--help"], ["sky", "--help"],
                     ["status", "--help"], ["status"], ["info", "literals", "-f", "json"],
                     ["bogus"], ["natal", "--bogus"], ["natal", "--date", "invalid"],
                     ["call", "missing.target"], ["natal", "--engine", "leb"]]:
            pair(repr(argv), argv, "cli", success=False)
        manifest = json.loads((ROOT / "gallery/gallery-manifest.json").read_text())
        for setup in manifest["profile_setup"]:
            shutil.rmtree(home)
            home.mkdir()
            left = run(before, setup["argv"])
            stored = {str(p.relative_to(home)): p.read_bytes() for p in home.rglob("*.json")}
            shutil.rmtree(home)
            home.mkdir()
            right = run(after, setup["argv"])
            stored_after = {str(p.relative_to(home)): p.read_bytes() for p in home.rglob("*.json")}
            if left != right or stored != stored_after or left[0] != 0:
                report["failures"].append({"case": "profile-" + setup["name"]})
                raise ValueError("profile output/store mismatch")
            report["cli"] += 1
        shutil.rmtree(home)
        home.mkdir()
        for setup in manifest["profile_setup"]:
            if run(before, setup["argv"])[0] != 0:
                raise ValueError("fixed profile setup failed")
        for case in manifest["cases"]:
            argv, index = [], 0
            while index < len(case["render_argv"]):
                word = case["render_argv"][index]
                if word in ("--style", "--theme", "--svg-variant", "-o", "--output"):
                    index += 2
                    continue
                argv.append(word)
                index += 1
            for style, theme, variant in itertools.product(
                    ("classic", "modern"), ("classic", "dark", "black-and-white"),
                    ("full", "wheel", "aspect-grid")):
                pair(case["id"] + "-" + style + "-" + theme + "-" + variant,
                     argv + ["--style", style, "--theme", theme, "--svg-variant", variant,
                             "-o", str(svg)], "gallery_svg")
    except Exception as error:
        report["error"] = str(error)
        raise
    finally:
        (output / "report.json").write_text(json.dumps(report, indent=2) + "\n")
    return report


def main():
    """Require explicit executables/data and emit a target-only comparison report."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--before", type=Path, required=True)
    parser.add_argument("--after", type=Path, required=True)
    parser.add_argument("--ephe-path", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    report = compare_binaries(args.before, args.after, args.ephe_path, args.output)
    print(json.dumps({key: report[key] for key in ("matrix", "gallery_svg", "cli", "failures")}))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
