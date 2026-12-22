#!/usr/bin/env python3
"""Check the native CLI package, generated manual and a supplied binary.

The historical script name is retained for tooling. No Python CLI is imported,
no build or installation is started, and no astronomical call is made. Every
frozen registry command is resolved through the executable's --help entry.
Use --wheel to check a freshly built binary wheel and its RECORD as well.
"""
from __future__ import annotations

import argparse
import os
import re
import shutil
import subprocess
import sys
import tempfile
import tomllib
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from scripts.generate_cli_manpage import MANPAGE_PATH, registry, render_manpage
from tools.checks.cli_package_contents import check_tree, wheel_errors


def help_commands(output: str) -> set[str]:
    """Read only the native help menu's command rows, without parser emulation."""
    return set(re.findall(r"^    ([a-z][a-z0-9-]*)\s{2,}\S", output, re.MULTILINE))


def check_binary(binary: Path) -> list[str]:
    """Check version and complete help routing under isolated HOME/XDG paths."""
    errors = []
    commands = registry()
    version = tomllib.loads((ROOT / "cli/pyproject.toml").read_text())["project"]["version"]
    with tempfile.TemporaryDirectory(prefix="kerykeion-cli-package-") as directory:
        environment = dict(os.environ, HOME=directory, XDG_CONFIG_HOME=directory,
                           KERYKEION_BACKEND="swisseph", KERYKEION_EPHE_PATH="")

        def run(arguments):
            result = subprocess.run([str(binary), *arguments], capture_output=True, text=True, check=False,
                                    env=environment, cwd=directory, timeout=30)
            if result.returncode or result.stderr or not result.stdout.strip():
                errors.append(f"native command refused clean help/version: {arguments}")
            return result.stdout

        if run(["--version"]).strip() != version:
            errors.append("native executable version differs from the CLI package")
        root_names = {row["path"][0] for row in commands["commands"]}
        if help_commands(run(["--help"])) != root_names:
            errors.append("native root command list differs from the frozen registry")
        for group in commands["groups"]:
            name = group["name"]
            expected = {row["path"][1] for row in commands["commands"]
                        if len(row["path"]) == 2 and row["path"][0] == name}
            if help_commands(run([name, "--help"])) != expected:
                errors.append("native group command list differs from the registry: " + name)
        for row in commands["commands"]:
            run([*row["path"], "--help"])
    return errors


def main(argv=None) -> int:
    """Return failure for any package, manual, executable or optional wheel defect."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=shutil.which("kerykeion"))
    parser.add_argument("--wheel", type=Path)
    args = parser.parse_args(argv)
    if args.binary is None:
        parser.error("supply --binary or install kerykeion on PATH")
    errors = check_tree()
    if not MANPAGE_PATH.is_file() or MANPAGE_PATH.read_text() != render_manpage():
        errors.append("manual drift: run python scripts/generate_cli_manpage.py")
    try:
        errors += check_binary(Path(args.binary).resolve())
        if args.wheel:
            errors += wheel_errors(args.wheel)
    except (OSError, subprocess.SubprocessError, ValueError, zipfile.BadZipFile) as error:
        errors.append(f"packaging check could not complete: {error}")
    for error in errors:
        print("FAIL:", error)
    print(f"native CLI package/manual/help: {len(errors)} failures")
    return int(bool(errors))


if __name__ == "__main__":
    raise SystemExit(main())
