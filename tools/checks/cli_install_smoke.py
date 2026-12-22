#!/usr/bin/env python3
"""Exercise the standalone CLI from an isolated installation.

Build into a scratch prefix or use an existing installation. Use temporary
configuration and profiles to check version, help, status, offline charts,
techniques, SVG output and user error exits.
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

failures: list[str] = []


def fail(message: str) -> None:
    failures.append(message)


def run(binary: Path, args: list[str], env: dict[str, str]) -> tuple[str, str, int]:
    try:
        out = subprocess.run(
            [str(binary), *args], capture_output=True, text=True,
            env=env, timeout=300,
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

    owned_scratch = tempfile.TemporaryDirectory(prefix="kerykeion-cli04b-") if not parsed.scratch else None
    scratch = Path(parsed.scratch or owned_scratch.name)
    home = scratch / "home"
    env = dict(os.environ)
    env["HOME"] = str(home)
    env["XDG_CONFIG_HOME"] = str(home / ".config")
    env["XDG_DATA_HOME"] = str(home / ".local" / "share")
    env["KERYKEION_BACKEND"] = "libephemeris"
    env.setdefault("LIBEPHEMERIS_DATA_DIR", str(Path.home() / ".libephemeris"))
    env["KERYKEION_CLI_FORMAT"] = "json"
    home.mkdir(parents=True, exist_ok=True)

    if parsed.install_root:
        root = Path(parsed.install_root)
    else:
        root = scratch / "install-root"
        install = subprocess.run(
            ["cargo", "install", "--locked", "--path", "crates/cli", "--root", str(root),
             "--offline", "--quiet"],
            capture_output=True, text=True, cwd=str(WORKSPACE), timeout=600,
        )
        if install.returncode != 0:
            fail(f"INSTALL: cargo install failed: {install.stderr.strip()[-2000:]}")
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
    if not os.access(binary, os.X_OK):
        fail(f"INSTALL: {binary} is not executable")
    else:
        mode = binary.stat().st_mode
        if not stat.S_ISREG(mode):
            fail(f"INSTALL: {binary} is not a regular file")
    print(f"INSTALL: {binary} present and executable")

    # VERSION / HELP.
    out, err, code = run(binary, ["--version"], env)
    if code != 0:
        fail(f"VERSION: exit {code}: {err.strip()[:300]}")
    version = tomllib.loads((WORKSPACE / "crates/cli/Cargo.toml").read_text())["package"]["version"]
    if out.strip() != version:
        fail(f"VERSION: unexpected identity text: {out.strip()[:200]!r}")
    print(f"VERSION: exit {code} package version matches")
    _, _, code = run(binary, ["--help"], env)
    if code != 0:
        fail(f"HELP: exit {code}")
    print(f"HELP: exit {code}")

    # STATUS on an empty store.
    out, err, code = run(binary, ["status", "-f", "json"], env)
    if code != 0:
        fail(f"STATUS: exit {code}: {err.strip()[:300]}")
    else:
        try:
            payload = json.loads(out)
        except json.JSONDecodeError as exc:
            fail(f"STATUS: stdout is not JSON: {exc}")
        else:
            if "backend" not in payload or "backend_version" not in payload:
                fail("STATUS: backend identity fields missing")
            elif payload["backend"] != "libephemeris" or not str(payload["backend_version"]).startswith(LEB_ID):
                fail("STATUS: LibEphemeris version differs")
    print(f"STATUS: exit {code} with backend identity")

    # Offline inline natal subject; stdout must stay parseable JSON.
    natal_inline = ["natal", "--date", "1990-07-15", "--time", "10:30",
                    "--lat", "41.9", "--lng", "12.5", "--tz", "Europe/Rome",
                    "--name", "Ada", "-f", "json"]
    out, err, code = run(binary, natal_inline, env)
    if code != 0:
        fail(f"NATAL: exit {code}: {err.strip()[:300]}")
    else:
        try:
            payload = json.loads(out)
        except json.JSONDecodeError as exc:
            fail(f"NATAL: stdout is not clean JSON: {exc}")
        else:
            sun = payload.get("sun", {}).get("abs_pos")
            if payload.get("name") != "Ada":
                fail(f"NATAL: name is {payload.get('name')!r}, want Ada")
            if payload.get("tz_str") != "Europe/Rome":
                fail(f"NATAL: tz is {payload.get('tz_str')!r}")
            if not isinstance(sun, (int, float)) or not 110.0 <= sun <= 115.0:
                fail(f"NATAL: Sun abs_pos {sun!r} outside Cancer window")
            if payload.get("houses_system_identifier") != "P":
                fail("NATAL: default houses system is not P")
    print(f"NATAL: exit {code} real offline subject")

    # Stored profiles + one chart command.
    for name, date, time, lat, lng, tz in [
            ("ada", "1990-07-15", "10:30", "41.9", "12.5", "Europe/Rome"),
            ("bob", "1988-03-02", "08:15", "40.7", "-74.0", "America/New_York")]:
        _, err, code = run(binary, ["subject", "save", name, "--date", date,
                                    "--time", time, "--lat", lat, "--lng", lng,
                                    "--tz", tz], env)
        if code != 0:
            fail(f"CHART: seed profile {name} exit {code}: {err.strip()[:300]}")
    out, err, code = run(binary, ["synastry", "-s", "ada", "-S", "bob",
                                  "-f", "json"], env)
    if code != 0:
        fail(f"CHART: synastry exit {code}: {err.strip()[:300]}")
    else:
        try:
            payload = json.loads(out)
        except json.JSONDecodeError as exc:
            fail(f"CHART: stdout is not clean JSON: {exc}")
        else:
            if payload.get("chart_type") != "Synastry":
                fail(f"CHART: chart_type is {payload.get('chart_type')!r}")
    print(f"CHART: synastry exit {code} over stored profiles")

    # One technique route.
    out, err, code = run(binary, ["technique", "profections", "-s", "ada",
                                  "-f", "json"], env)
    if code != 0:
        fail(f"TECHNIQUE: profections exit {code}: {err.strip()[:300]}")
    else:
        try:
            payload = json.loads(out)
        except json.JSONDecodeError as exc:
            fail(f"TECHNIQUE: stdout is not clean JSON: {exc}")
        else:
            if "current" not in payload:
                fail("TECHNIQUE: profections payload has no current block")
    print(f"TECHNIQUE: profections exit {code}")

    # SVG export off a stored profile.
    out, err, code = run(binary, ["natal", "-s", "ada", "-f", "svg"], env)
    if code != 0:
        fail(f"SVG: exit {code}: {err.strip()[:300]}")
    elif "<svg" not in out:
        fail("SVG: no <svg markup on stdout")
    print(f"SVG: exit {code} drawn markup")

    # Failure paths keep the pinned exit roles.
    _, err, code = run(binary, ["frobnicate"], env)
    if code != 2:
        fail(f"FAILURES: unknown command exit {code}, want 2")
    if "invalid choice" not in err or "frobnicate" not in err:
        fail(f"FAILURES: unknown-command stderr text: {err.strip()[:200]!r}")
    bad = ["natal", "--date", "1990-13-45", "--time", "10:30", "--lat", "41.9",
           "--lng", "12.5", "--tz", "Europe/Rome", "-f", "json"]
    bad_out, err, code = run(binary, bad, env)
    if code != 4:
        fail(f"FAILURES: bad date exit {code}, want 4")
    if bad_out != "":
        fail("FAILURES: refused natal emitted a payload on stdout")
    _, err, code = run(binary, ["technique", "nope", "-s", "ada"], env)
    if code != 2:
        fail(f"FAILURES: unknown technique exit {code}, want 2")
    print("FAILURES: exit 2/4/2 roles hold")

    # ISOLATION: scratch HOME/XDG roots only; no Python in the install tree.
    for key in ("HOME", "XDG_CONFIG_HOME", "XDG_DATA_HOME"):
        if not env[key].startswith(str(scratch)):
            fail(f"ISOLATION: {key} escapes the scratch tree: {env[key]}")
    py_files = sorted(p.relative_to(root).as_posix()
                      for p in root.rglob("*.py")) if root.is_dir() else []
    if py_files:
        fail(f"ISOLATION: .py files under install root: {py_files[:5]}")
    print(f"ISOLATION: scratch-rooted env, {len(py_files)} .py files installed")

    print(f"failures={len(failures)}")
    for message in failures:
        print(f"FAIL: {message}")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
