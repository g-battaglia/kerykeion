#!/usr/bin/env python3
"""Run documented chart commands from an isolated CLI installation.

Use an external working directory and scratch configuration. Check chart
variants, profile-backed synastry and explicit local ephemeris data. Supply
an existing install prefix to skip the build.
"""

from __future__ import annotations

import argparse
import json
import os
import stat
import subprocess
import sys
import tempfile
import tomllib
from pathlib import Path

WORKSPACE = Path(__file__).resolve().parents[2]
LEB_VERSION = tomllib.loads((WORKSPACE / "Cargo.toml").read_text())["dependencies"]["libephemeris-core"]["version"]
LEB_ID = "libephemeris-core/" + LEB_VERSION.removeprefix("=") + "@"
CLI_VERSION = tomllib.loads((WORKSPACE / "crates/cli/Cargo.toml").read_text())["package"]["version"]

failures: list[str] = []


def fail(message: str) -> None:
    failures.append(message)


def run(binary: Path, args: list[str], env: dict[str, str],
        cwd: Path) -> tuple[str, str, int]:
    try:
        out = subprocess.run(
            [str(binary), *args], capture_output=True, text=True,
            env=env, cwd=str(cwd), timeout=300,
        )
    except (OSError, subprocess.SubprocessError) as exc:
        fail(f"run {args}: could not execute {binary}: {exc}")
        return "", "", -1
    return out.stdout, out.stderr, out.returncode


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--install-root", default=None)
    parser.add_argument("--scratch", default=None)
    parsed = parser.parse_args()

    owned_scratch = tempfile.TemporaryDirectory(prefix="kerykeion-rel06a-") if not parsed.scratch else None
    scratch = Path(parsed.scratch or owned_scratch.name)
    home = scratch / "home"
    workdir = scratch / "work"
    home.mkdir(parents=True, exist_ok=True)
    workdir.mkdir(parents=True, exist_ok=True)

    env = dict(os.environ)
    env["HOME"] = str(home)
    env["XDG_CONFIG_HOME"] = str(home / ".config")
    env["XDG_DATA_HOME"] = str(home / ".local" / "share")
    env["KERYKEION_BACKEND"] = "libephemeris"
    env.setdefault("LIBEPHEMERIS_DATA_DIR", str(Path.home() / ".libephemeris"))
    for key in [k for k in env
                if k == "PYTHONPATH" or k == "VIRTUAL_ENV"
                or k.startswith("CARGO_") or k.startswith("RUST")]:
        del env[key]

    leb_file = Path(env["LIBEPHEMERIS_DATA_DIR"]) / "leb" / "base_core.leb2"
    if not leb_file.is_file():
        fail(f"EXPLICIT-DATA: local LEB file missing: {leb_file}")
        print(f"failures={len(failures)}")
        for message in failures:
            print(f"FAIL: {message}")
        return 1

    if parsed.install_root:
        root = Path(parsed.install_root)
    else:
        root = scratch / "install-root"
        install = subprocess.run(
            ["cargo", "install", "--locked", "--offline", "--path",
             "crates/cli", "--root", str(root), "--quiet"],
            capture_output=True, text=True, cwd=str(WORKSPACE), timeout=900,
        )
        if install.returncode != 0:
            fail(f"INSTALL: cargo install failed: "
                 f"{install.stderr.strip()[-2000:]}")
            print(f"failures={len(failures)}")
            for message in failures:
                print(f"FAIL: {message}")
            return 1
    binary = root / "bin" / "kerykeion"
    if not binary.is_file():
        fail(f"INSTALL: no installed binary at {binary}")
        print(f"failures={len(failures)}")
        for message in failures:
            print(f"FAIL: {message}")
        return 1
    mode = binary.stat().st_mode
    if not (stat.S_ISREG(mode) and os.access(binary, os.X_OK)):
        fail(f"INSTALL: {binary} is not a regular executable file")
    print(f"INSTALL: {binary} present and executable")

    # README-FLOW: documented first-chart probes in shipped context.
    out, _, code = run(binary, ["--version"], env, workdir)
    if code != 0 or out.strip() != CLI_VERSION:
        fail(f"README-FLOW: --version exit {code}: {out.strip()[:200]!r}")
    print(f"README-FLOW: version exit {code} package version matches")
    status_out, err, code = run(binary, ["status", "--check"], env, workdir)
    if code != 0:
        fail(f"README-FLOW: status --check exit {code}: {err.strip()[:300]}")
    else:
        try:
            status = json.loads(status_out)
        except json.JSONDecodeError as exc:
            fail(f"README-FLOW: status is not JSON: {exc}")
        else:
            if status.get("backend") != "libephemeris" or not str(status.get("backend_version")).startswith(LEB_ID):
                fail("README-FLOW: LibEphemeris version differs")
    print(f"README-FLOW: status --check exit {code} pinned native identity")
    out, err, code = run(binary, ["natal", "--date", "1990-06-15",
                                  "--time", "12:30", "--lat", "51.5074",
                                  "--lng", "0.0", "--tz", "Etc/GMT",
                                  "--name", "Ada", "-f", "text"],
                         env, workdir)
    if code != 0 or "Ada — Subject Report" not in out:
        fail(f"README-FLOW: natal text exit {code}: {err.strip()[:300]}")
    print(f"README-FLOW: natal text exit {code} subject report")
    svg_path = workdir / "ada.svg"
    _, err, code = run(binary, ["natal", "--date", "1990-06-15",
                                "--time", "12:30", "--lat", "51.5074",
                                "--lng", "0.0", "--tz", "Etc/GMT",
                                "--name", "Ada", "-f", "svg",
                                "-o", str(svg_path)], env, workdir)
    svg_text = svg_path.read_text(encoding="utf-8") if svg_path.is_file() \
        else ""
    if code != 0 or "<svg" not in svg_text:
        fail(f"README-FLOW: natal svg exit {code}: {err.strip()[:300]}")
    print(f"README-FLOW: natal svg exit {code} ({len(svg_text)} bytes)")

    # USAGE-EXT: remaining README-documented usage paths (rendering section).
    natal_base = ["natal", "--date", "1990-06-15", "--time", "12:30",
                  "--lat", "51.5074", "--lng", "0.0", "--tz", "Etc/GMT",
                  "--name", "Ada"]
    wheel_path = workdir / "ada-wheel.svg"
    _, err, code = run(binary, [*natal_base, "-f", "svg",
                                "--svg-variant", "wheel",
                                "-o", str(wheel_path)], env, workdir)
    wheel_text = wheel_path.read_text(encoding="utf-8") \
        if wheel_path.is_file() else ""
    if code != 0 or "<svg" not in wheel_text:
        fail(f"USAGE-EXT: wheel-only svg exit {code}: {err.strip()[:300]}")
    print(f"USAGE-EXT: wheel-only svg exit {code} ({len(wheel_text)} bytes)")
    grid_path = workdir / "ada-grid.svg"
    _, err, code = run(binary, [*natal_base, "-f", "svg",
                                "--svg-variant", "aspect-grid",
                                "-o", str(grid_path)], env, workdir)
    grid_text = grid_path.read_text(encoding="utf-8") \
        if grid_path.is_file() else ""
    if code != 0 or "<svg" not in grid_text:
        fail(f"USAGE-EXT: grid-only svg exit {code}: {err.strip()[:300]}")
    print(f"USAGE-EXT: grid-only svg exit {code} ({len(grid_text)} bytes)")
    _, err, code = run(binary, ["subject", "save", "ada",
                                "--date", "1990-06-15",
                                "--time", "12:30", "--lat", "51.5074",
                                "--lng", "0.0", "--tz", "Etc/GMT"],
                         env, workdir)
    if code != 0:
        fail(f"USAGE-EXT: subject save ada exit {code}: {err.strip()[:300]}")
    _, err, code = run(binary, ["subject", "save", "bob",
                                "--date", "1985-03-20",
                                "--time", "08:00", "--lat", "40.7",
                                "--lng", "-74.0", "--tz", "Etc/GMT"],
                         env, workdir)
    if code != 0:
        fail(f"USAGE-EXT: subject save bob exit {code}: {err.strip()[:300]}")
    syn_path = workdir / "syn.svg"
    out, err, code = run(binary, ["synastry", "-s", "ada", "-S", "bob",
                                  "-f", "svg", "-o", str(syn_path)],
                         env, workdir)
    syn_text = syn_path.read_text(encoding="utf-8") \
        if syn_path.is_file() else ""
    if code != 0 or "<svg" not in syn_text:
        fail(f"USAGE-EXT: dual synastry svg exit {code}: "
             f"{err.strip()[:300]}")
    print(f"USAGE-EXT: dual synastry svg exit {code} "
          f"({len(syn_text)} bytes)")
    out, err, code = run(binary, [*natal_base, "-f", "svg",
                                  "--svg-variant", "bogus",
                                  "-o", str(workdir / "bogus.svg")],
                         env, workdir)
    if code != 4 or "--svg-variant must be one of" not in (out + err):
        fail(f"USAGE-EXT: bogus variant refusal exit {code}: "
             f"{(out + err).strip()[:300]}")
    print(f"USAGE-EXT: bogus variant refusal exit {code}")

    # EXPLICIT-DATA: real LEB file outside scratch, explicit backend request.
    leb_env = dict(env)
    leb_env["KERYKEION_BACKEND"] = "leb"
    leb_env["KERYKEION_LEB_FILE"] = str(leb_file)
    out, err, code = run(binary, ["status", "--check"], leb_env, workdir)
    if code != 0:
        fail(f"EXPLICIT-DATA: leb status --check exit {code}: "
             f"{err.strip()[:300]}")
    else:
        try:
            payload = json.loads(out)
        except json.JSONDecodeError as exc:
            fail(f"EXPLICIT-DATA: status stdout is not JSON: {exc}")
        else:
            if payload.get("backend") != "libephemeris":
                fail(f"EXPLICIT-DATA: backend is "
                     f"{payload.get('backend')!r}, want libephemeris")
            if not str(payload.get("backend_version")).startswith(LEB_ID):
                fail("EXPLICIT-DATA: pinned LEB version missing from "
                     f"backend_version: {payload.get('backend_version')!r}")
    print(f"EXPLICIT-DATA: leb status --check exit {code} pinned identity")
    out, err, code = run(binary, ["natal", "--date", "1990-07-15",
                                  "--time", "10:30", "--lat", "41.9",
                                  "--lng", "12.5", "--tz", "Europe/Rome",
                                  "--name", "Ada", "-f", "json"],
                         leb_env, workdir)
    if code != 0:
        fail(f"EXPLICIT-DATA: leb natal exit {code}: {err.strip()[:300]}")
    else:
        try:
            payload = json.loads(out)
        except json.JSONDecodeError as exc:
            fail(f"EXPLICIT-DATA: leb natal stdout is not JSON: {exc}")
        else:
            sun = payload.get("sun", {})
            if payload.get("name") != "Ada":
                fail(f"EXPLICIT-DATA: name is {payload.get('name')!r}")
            if payload.get("houses_system_identifier") != "P":
                fail("EXPLICIT-DATA: default houses system is not P")
            if sun.get("source") != "LEB":
                fail(f"EXPLICIT-DATA: Sun source is {sun.get('source')!r}, "
                     f"want LEB")
            pos = sun.get("abs_pos")
            if not isinstance(pos, (int, float)) or not 110.0 <= pos <= 115.0:
                fail(f"EXPLICIT-DATA: Sun abs_pos {pos!r} outside "
                     f"Cancer window")
    print(f"EXPLICIT-DATA: leb natal exit {code} real LEB subject")
    leb_wheel = workdir / "ada-leb-wheel.svg"
    _, err, code = run(binary, ["natal", "--date", "1990-07-15",
                                "--time", "10:30", "--lat", "41.9",
                                "--lng", "12.5", "--tz", "Europe/Rome",
                                "--name", "Ada", "-f", "svg",
                                "--svg-variant", "wheel",
                                "-o", str(leb_wheel)], leb_env, workdir)
    leb_wheel_text = leb_wheel.read_text(encoding="utf-8") \
        if leb_wheel.is_file() else ""
    if code != 0 or "<svg" not in leb_wheel_text:
        fail(f"USAGE-EXT: leb wheel-only svg exit {code}: "
             f"{err.strip()[:300]}")
    print(f"USAGE-EXT: leb wheel-only svg exit {code} "
          f"({len(leb_wheel_text)} bytes)")

    # INDEPENDENCE: outside-checkout cwd, stripped env, no Python payload.
    try:
        workdir.relative_to(WORKSPACE)
        fail(f"INDEPENDENCE: workdir {workdir} is inside the checkout")
    except ValueError:
        pass
    for key in ("PYTHONPATH", "VIRTUAL_ENV"):
        if key in env:
            fail(f"INDEPENDENCE: {key} still present in runtime env")
    if any(k.startswith(("CARGO_", "RUST")) for k in env):
        fail("INDEPENDENCE: CARGO_/RUST keys still present in runtime env")
    py_files = sorted(p.relative_to(root).as_posix()
                      for p in root.rglob("*.py")) if root.is_dir() else []
    if py_files:
        fail(f"INDEPENDENCE: .py files under install root: {py_files[:5]}")
    print(f"INDEPENDENCE: outside-checkout cwd, stripped env, "
          f"{len(py_files)} .py files installed")

    print(f"failures={len(failures)}")
    for message in failures:
        print(f"FAIL: {message}")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
