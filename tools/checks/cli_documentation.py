#!/usr/bin/env python3
"""Check current native CLI documentation and optional installed-binary recipes.

--docs-only checks the generated manual, command inventory and exit-code docs
without executing application code. Supply --binary to additionally resolve its
help tree and run the offline guide recipes with bundled Base data in a
temporary HOME/XDG store. This tool never builds, installs or imports a Python CLI package.
"""

from __future__ import annotations

import argparse
import json
import re
import shutil
import subprocess
import sys
import tempfile
import tomllib
from pathlib import Path

WORKSPACE = Path(__file__).resolve().parents[2]
MAN_PAGE = WORKSPACE / "cli/man/man1/kerykeion.1"
CLI_MAIN = WORKSPACE / "crates/cli/src/main.rs"
OPTIONS_CASES = WORKSPACE / "validation/references/reference-cli-options/cases.json"

failures: list[str] = []


def fail(message: str) -> None:
    failures.append(message)


def run(binary: Path, args: list[str], env: dict[str, str],
        cwd: Path) -> tuple[str, str, int]:
    try:
        out = subprocess.run(
            [str(binary), *args], capture_output=True, text=True,
            env=env, cwd=str(cwd), timeout=300, check=False,
        )
    except (OSError, subprocess.SubprocessError) as exc:
        fail(f"run {args}: could not execute {binary}: {exc}")
        return "", "", -1
    return out.stdout, out.stderr, out.returncode


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--docs-only", action="store_true")
    parser.add_argument("--binary", type=Path)
    args = parser.parse_args(argv)
    if not args.docs_only and args.binary is None:
        parser.error("supply --docs-only or --binary; this checker never builds")
    failures.clear()

    # MAN-EXISTS / MAN-HEADER.
    if not MAN_PAGE.is_file():
        fail("MAN-EXISTS: cli/man/man1/kerykeion.1 missing")
        print(f"failures={len(failures)}")
        for message in failures:
            print(f"FAIL: {message}")
        return 1
    man = MAN_PAGE.read_text(encoding="utf-8")
    if not man.strip():
        fail("MAN-EXISTS: man page is empty")
    header = next((line for line in man.splitlines()
                   if line.startswith(".TH ")), "")
    if not header.startswith(".TH KERYKEION 1"):
        fail(f"MAN-HEADER: bad .TH line: {header!r}")
    version = tomllib.loads((WORKSPACE / "cli/pyproject.toml").read_text())["project"]["version"]
    if f"kerykeion-cli {version}" not in header:
        fail(f"MAN-HEADER: package version missing: {header!r}")
    if "python -m" in man or "kerykeion_cli:main" in man:
        fail("MAN-HEADER: Python entry-point text remains in the man page")
    print(f"MAN-HEADER: {header[:90]!r}")
    probe = subprocess.run(
        ["man", "-M", str(MAN_PAGE.parents[1]), "-w", "kerykeion"],
        capture_output=True, text=True, check=False, timeout=60,
    ) if _have("man") else None
    if probe is not None and probe.returncode != 0:
        fail(f"MAN-EXISTS: man -M lookup failed: {probe.stderr.strip()[:200]}")
    print(f"MAN-EXISTS: {MAN_PAGE.stat().st_size} bytes, "
          f"man-resolves={probe.returncode if probe else 'skip-no-man'}")

    # MAN-SECTIONS.
    sections = [".SH NAME", ".SH SYNOPSIS", ".SH DESCRIPTION",
                ".SH GLOBAL FLAGS", ".SH COMMANDS", ".SH OUTPUT FORMATS",
                ".SH SUBJECT PROFILES", ".SH ENVIRONMENT", ".SH FILES",
                ".SH EXIT STATUS", ".SH EXAMPLES", ".SH SEE ALSO"]
    missing_sections = [s for s in sections if s not in man]
    if missing_sections:
        fail(f"MAN-SECTIONS: missing {missing_sections}")
    print(f"MAN-SECTIONS: {len(sections) - len(missing_sections)}/{len(sections)}")

    # Static declaration drift is checked against the same frozen native registry.
    if str(WORKSPACE) not in sys.path:
        sys.path.insert(0, str(WORKSPACE))
    from scripts.generate_cli_manpage import collect_commands, esc, render_manpage
    if man != render_manpage():
        fail("MAN-CONTENT: generated manual has drifted")
    for command in collect_commands():
        if ".B " + esc("kerykeion " + command + " [flags]") not in man:
            fail("MAN-COMMANDS: missing " + command)
    for code in ("0", "1", "2", "4", "5", "6", "7", "8", "9", "130"):
        if not re.search(rf"^\.B {code}$", man, re.MULTILINE):
            fail("MAN-EXITS: missing " + code)
    if args.docs_only:
        for message in failures:
            print("FAIL:", message)
        print(f"native CLI documentation: {len(failures)} failures")
        return int(bool(failures))
    binary = args.binary.resolve()
    scratch_owner = tempfile.TemporaryDirectory(prefix="kerykeion-cli04c-")
    scratch = Path(scratch_owner.name)
    home = scratch / "home"
    home.mkdir(parents=True, exist_ok=True)
    from tools.checks.verify_wheel_install import environment
    env = environment(home)
    env["XDG_DATA_HOME"] = str(home / ".local" / "share")

    # MAN-COMMANDS: forward (man -> binary) and reverse (binary -> man).
    # Roff escapes are normalized first (``\-`` renders as ``-``).
    plain = man.replace("\\-", "-")
    entries = re.findall(r"^\.B kerykeion ((?:[a-z0-9][a-z0-9\-]* ?)+?)"
                         r"(?: \[[^\]]*\])? \[flags\]",
                         plain, re.MULTILINE)
    if not entries:
        fail("MAN-COMMANDS: no command entries parsed from the man page")
    top_help, _, top_code = run(binary, ["--help"], env, scratch)
    if top_code != 0:
        fail(f"MAN-COMMANDS: top --help exit {top_code}")
    from scripts.check_python_cli import help_commands
    top_names = sorted(help_commands(top_help))
    groups = {command.split()[0] for command in collect_commands() if " " in command}
    for entry in entries:
        tokens = entry.split()
        _, _, code = run(binary, [*tokens, "--help"], env, scratch)
        if code != 0:
            fail(f"MAN-COMMANDS: kerykeion {entry} --help exit {code}")
    documented = set(entries)
    for name in top_names:
        if name in groups:
            if not any(e == name or e.startswith(name + " ") for e in documented):
                fail(f"MAN-COMMANDS: --help group {name!r} has no man entry")
        elif name not in documented:
            fail(f"MAN-COMMANDS: --help command {name!r} has no man entry")
    # The public call dispatcher is documented and appears in root help.
    if "call" not in documented:
        fail("MAN-COMMANDS: kerykeion call entry missing from the man page")
    print(f"MAN-COMMANDS: {len(entries)} man entries vs "
          f"{len(top_names)} top-level commands "
          f"(including call)")

    # MAN-EXITS: all ten contract codes documented.
    exit_block = man.split(".SH EXIT STATUS", 1)[1].split(".SH EXAMPLES", 1)[0] \
        if ".SH EXIT STATUS" in man else ""
    missing_codes = [c for c in ("0", "1", "2", "4", "5", "6", "7", "8", "9", "130")
                     if not re.search(rf"^\.B {c}$", exit_block, re.MULTILINE)]
    if missing_codes:
        fail(f"MAN-EXITS: codes missing from EXIT STATUS: {missing_codes}")
    print(f"MAN-EXITS: {10 - len(missing_codes)}/10 codes documented")

    # GUIDE-FIRST-CHART (pin cli/README.md recipes).
    out, err, code = run(binary, ["status", "--check", "-f", "json"], env, scratch)
    if code != 0:
        fail(f"GUIDE-FIRST-CHART: status --check exit {code}: {err.strip()[:200]}")
    out, err, code = run(binary, ["subject", "save", "example", "--name",
                                  "Example Person", "--date", "1990-07-15",
                                  "--time", "18:00", "--lat", "51.5074",
                                  "--lng", "-0.1278", "--tz", "Europe/London",
                                  "--offline"], env, scratch)
    if code != 0:
        fail(f"GUIDE-FIRST-CHART: subject save exit {code}: {err.strip()[:200]}")
    out, err, code = run(binary, ["natal", "-s", "example", "-f", "text"],
                         env, scratch)
    if code != 0 or not out.strip():
        fail(f"GUIDE-FIRST-CHART: natal text exit {code}, "
             f"{len(out)} stdout chars")
    out, err, code = run(binary, ["natal", "-s", "example", "-f", "json",
                                  "--envelope", "-o", "example.json"], env, scratch)
    if code != 0:
        fail(f"GUIDE-FIRST-CHART: enveloped natal exit {code}: {err.strip()[:200]}")
    else:
        try:
            payload = json.loads((scratch / "example.json").read_text())
        except (OSError, json.JSONDecodeError) as exc:
            fail(f"GUIDE-FIRST-CHART: example.json unreadable: {exc}")
        else:
            if sorted(payload.keys()) != ["data", "kerykeion", "warnings"]:
                fail("GUIDE-FIRST-CHART: envelope keys are not "
                     f"{['data', 'kerykeion', 'warnings']}")
    out, err, code = run(binary, ["natal", "-s", "example", "-f", "svg",
                                  "-o", "example.svg", "--theme", "dark"],
                         env, scratch)
    if code != 0:
        fail(f"GUIDE-FIRST-CHART: themed svg exit {code}: {err.strip()[:200]}")
    elif "<svg" not in (scratch / "example.svg").read_text(encoding="utf-8",
                                                           errors="replace"):
        fail("GUIDE-FIRST-CHART: example.svg has no <svg markup")
    out, err, code = run(binary, ["natal", "-s", "example", "-f", "xml",
                                  "-o", "example.xml"], env, scratch)
    if code != 0:
        fail(f"GUIDE-FIRST-CHART: xml exit {code}: {err.strip()[:200]}")
    elif not (scratch / "example.xml").read_text().lstrip().startswith("<"):
        fail("GUIDE-FIRST-CHART: example.xml is not markup")
    print("GUIDE-FIRST-CHART: checked status/save/text/envelope/svg/xml")

    # GUIDE-WORKFLOW (discover, calculate, inspect + output contracts).
    if "kerykeion call --list" not in (WORKSPACE / "cli/README.md").read_text():
        fail("GUIDE-WORKFLOW: cli/README.md workflow recipe missing")
    out, _, code = run(binary, ["--help"], env, scratch)
    if code != 0:
        fail("GUIDE-WORKFLOW: --help exit nonzero")
    out, err, code = run(binary, ["info", "literals", "SiderealMode",
                                  "-f", "json"], env, scratch)
    if code != 0:
        fail(f"GUIDE-WORKFLOW: info literals exit {code}")
    else:
        try:
            if "SiderealMode" not in json.loads(out):
                fail("GUIDE-WORKFLOW: SiderealMode key missing")
        except json.JSONDecodeError as exc:
            fail(f"GUIDE-WORKFLOW: info literals stdout is not JSON: {exc}")
    out, err, code = run(binary, ["call", "--list", "-f", "json"], env, scratch)
    if code != 0:
        fail(f"GUIDE-WORKFLOW: call --list exit {code}")
    else:
        try:
            json.loads(out)
        except json.JSONDecodeError as exc:
            fail(f"GUIDE-WORKFLOW: call --list stdout is not JSON: {exc}")
    out, err, code = run(binary, ["call", "ProfectionsFactory.from_subject",
                                  "--explain", "-f", "json"], env, scratch)
    if code != 0:
        fail(f"GUIDE-WORKFLOW: call --explain exit {code}: {err.strip()[:200]}")
    out, err, code = run(binary, ["call", "ProfectionsFactory.from_subject",
                                  "-s", "example", "-f", "json"], env, scratch)
    if code != 0:
        fail(f"GUIDE-WORKFLOW: call dispatch exit {code}: {err.strip()[:200]}")
    else:
        try:
            if "current" not in json.loads(out):
                fail("GUIDE-WORKFLOW: profections dispatch has no current block")
        except json.JSONDecodeError as exc:
            fail(f"GUIDE-WORKFLOW: call dispatch stdout is not JSON: {exc}")
    out, err, code = run(binary, ["transits", "-s", "example", "--from",
                                  "2026-01-01", "--to", "2026-01-02",
                                  "--include-subjects", "--calculate-dignities",
                                  "-f", "json", "-o", "transits.json"],
                         env, scratch)
    if code != 0:
        fail(f"GUIDE-WORKFLOW: transits exit {code}: {err.strip()[:200]}")
    out, err, code = run(binary, ["sky", "lunations", "--from", "2026-01-01",
                                  "--to", "2026-02-01", "-f", "json"],
                         env, scratch)
    if code != 0:
        fail(f"GUIDE-WORKFLOW: sky lunations exit {code}: {err.strip()[:200]}")
    else:
        try:
            if "lunations" not in json.loads(out):
                fail("GUIDE-WORKFLOW: lunations key missing")
        except json.JSONDecodeError as exc:
            fail(f"GUIDE-WORKFLOW: sky lunations stdout is not JSON: {exc}")
    for sky in ("ingresses", "stations"):
        _, _, code = run(binary, ["sky", sky, "--help"], env, scratch)
        if code != 0:
            fail(f"GUIDE-WORKFLOW: sky {sky} --help exit {code}")
    out, err, code = run(binary, ["natal", "-s", "example", "-f", "json",
                                  "--envelope"], env, scratch)
    if code != 0:
        fail(f"GUIDE-WORKFLOW: envelope probe exit {code}")
    else:
        try:
            payload = json.loads(out)
            _shape = {"backend": payload["kerykeion"]["backend"],
                     "warnings": payload["warnings"],
                     "sun": payload["data"]["sun"]["sign"]}
        except (json.JSONDecodeError, KeyError, TypeError) as exc:
            fail(f"GUIDE-WORKFLOW: envelope jq-shape unreadable: {exc}")
    print("GUIDE-WORKFLOW: checked help/info/call/transits/sky/envelope")

    # GUIDE-MAN-EXAMPLES: all six shipped-page EXAMPLES blocks.
    examples = man.split(".SH EXAMPLES", 1)[1].split(".SH SEE ALSO", 1)[0] \
        if ".SH EXAMPLES" in man else ""
    for probe_cmd in ("subject save ada", "natal -s ada | jq",
                      "natal -s ada -f svg", "transits -s ada",
                      "info literals SiderealMode", "status --check"):
        if probe_cmd not in examples.replace("\\-", "-").replace("\\ ", " "):
            fail(f"GUIDE-MAN-EXAMPLES: example {probe_cmd!r} missing from page")
    out, err, code = run(binary, ["subject", "save", "ada", "--name",
                                  "Ada Lovelace", "--date", "1900-12-10",
                                  "--time", "18:00", "--lat", "51.5074",
                                  "--lng", "-0.1278", "--tz", "Europe/London",
                                  "--offline"], env, scratch)
    if code != 0:
        fail(f"GUIDE-MAN-EXAMPLES: 1900 save exit {code}: {err.strip()[:200]}")
    out, err, code = run(binary, ["natal", "-s", "ada"], env, scratch)
    if code != 0:
        fail(f"GUIDE-MAN-EXAMPLES: bare natal exit {code}: {err.strip()[:200]}")
    else:
        try:
            if not json.loads(out)["sun"]["sign"]:
                fail("GUIDE-MAN-EXAMPLES: piped natal has no sun sign")
        except (json.JSONDecodeError, KeyError, TypeError) as exc:
            fail(f"GUIDE-MAN-EXAMPLES: piped natal is not JSON: {exc}")
    out, err, code = run(binary, ["natal", "-s", "ada", "-f", "svg",
                                  "-o", "ada.svg", "--theme", "dark"],
                         env, scratch)
    if code != 0:
        fail(f"GUIDE-MAN-EXAMPLES: ada.svg exit {code}: {err.strip()[:200]}")
    elif "<svg" not in (scratch / "ada.svg").read_text(encoding="utf-8",
                                                       errors="replace"):
        fail("GUIDE-MAN-EXAMPLES: ada.svg has no <svg markup")
    out, err, code = run(binary, ["transits", "-s", "ada", "--from",
                                  "2026-01-01", "--to", "2026-12-31",
                                  "--events", "-f", "json", "-o",
                                  "year-events.json"], env, scratch)
    if code != 0:
        fail(f"GUIDE-MAN-EXAMPLES: year transits exit {code}: {err.strip()[:200]}")
    else:
        try:
            if "events" not in json.loads(
                    (scratch / "year-events.json").read_text()):
                fail("GUIDE-MAN-EXAMPLES: year transits have no events key")
        except (OSError, json.JSONDecodeError) as exc:
            fail(f"GUIDE-MAN-EXAMPLES: year-events.json unreadable: {exc}")
    _, _, code = run(binary, ["info", "literals", "SiderealMode"], env, scratch)
    if code != 0:
        fail(f"GUIDE-MAN-EXAMPLES: bare info literals exit {code}")
    _, _, code = run(binary, ["status", "--check"], env, scratch)
    if code != 0:
        fail(f"GUIDE-MAN-EXAMPLES: status --check exit {code}")
    print("GUIDE-MAN-EXAMPLES: checked six shipped-page recipes")

    # The historical example predates bundled Base coverage. Verify its
    # refusal separately so it does not contaminate the saved-profile batch.
    london = ["--time", "18:00", "--lat", "51.5074", "--lng", "-0.1278",
              "--tz", "Europe/London", "--offline"]
    out, err, code = run(binary, ["natal", "--name", "Ada Lovelace", "--date",
                                  "1815-12-10", *london, "-f", "json"], env, scratch)
    if code != 6 or out or "EphemerisRange" not in err:
        fail(f"GUIDE-COVERAGE: expected a Base range refusal, got exit {code}: {err[:200]}")

    # Use the offline London example from cli/README.md for successful exports.
    out, err, code = run(binary, ["subject", "save", "skillada", "--name", "Ada",
                                  "--date", "1990-07-15", *london], env, scratch)
    if code != 0:
        fail(f"GUIDE-SKILL: profile save exit {code}: {err.strip()[:200]}")
    out, err, code = run(binary, ["natal", "-s", "skillada", "-f", "json"],
                         env, scratch)
    if code != 0:
        fail(f"GUIDE-SKILL: skill natal exit {code}")
    else:
        try:
            signs = json.loads(out)
            if not (signs["sun"]["sign"] and signs["moon"]["sign"]
                    and signs["first_house"]["sign"]):
                fail("GUIDE-SKILL: sun/moon/first-house signs unreadable")
        except (json.JSONDecodeError, KeyError, TypeError) as exc:
            fail(f"GUIDE-SKILL: skill natal is not JSON: {exc}")
    out, err, code = run(binary, ["subject", "list", "-f", "text"], env, scratch)
    if code != 0 or "skillada" not in out.split():
        fail(f"GUIDE-SKILL: text list exit {code}, names={out.split()[:5]}")
    else:
        for name in out.split():
            _, err, code = run(binary, ["natal", "-s", name, "-f", "json",
                                        "-o", f"batch-{name}.json"], env, scratch)
            if code != 0:
                fail(f"GUIDE-SKILL: batch natal {name} exit {code}")
    out, err, code = run(binary, ["subject", "verify", "skillada", "-f",
                                  "json"], env, scratch)
    if code != 0:
        fail(f"GUIDE-SKILL: verify exit {code}: {err.strip()[:200]}")
    else:
        try:
            if json.loads(out).get("ok") is not True:
                fail("GUIDE-SKILL: verify .ok is not true")
        except json.JSONDecodeError as exc:
            fail(f"GUIDE-SKILL: verify stdout is not JSON: {exc}")
    out, err, code = run(binary, ["transits", "-s", "skillada", "--from",
                                  "2025-01-01", "--to", "2025-02-01",
                                  "--step-type", "days", "--step", "1",
                                  "--events", "-f", "json"], env, scratch)
    if code != 0:
        fail(f"GUIDE-SKILL: stepped transits exit {code}: {err.strip()[:200]}")
    else:
        try:
            json.loads(out)
        except json.JSONDecodeError as exc:
            fail(f"GUIDE-SKILL: stepped transits stdout is not JSON: {exc}")
    out, err, code = run(binary, ["natal", "-s", "skillada", "-f", "svg",
                                  "-o", "skill-wheel.svg", "--theme", "dark",
                                  "--transparent-background", "--svg-variant",
                                  "wheel"], env, scratch)
    if code != 0:
        fail(f"GUIDE-SKILL: wheel svg exit {code}: {err.strip()[:200]}")
    elif "<svg" not in (scratch / "skill-wheel.svg").read_text(
            encoding="utf-8", errors="replace"):
        fail("GUIDE-SKILL: skill-wheel.svg has no <svg markup")
    out, err, code = run(binary, ["natal", "-s", "skillada", "-f", "json",
                                  "-o", "skill-ci.json"], env, scratch)
    if code != 0:
        fail(f"GUIDE-SKILL: CI recipe exit {code}")
    elif not isinstance(json.loads((scratch / "skill-ci.json").read_text()), dict):
        fail("GUIDE-SKILL: CI recipe did not write a JSON object")
    out, err, code = run(binary, ["natal", "-s", "skillada", "-f", "json",
                                  "--envelope"], env, scratch)
    if code != 0:
        fail(f"GUIDE-SKILL: envelope warnings probe exit {code}")
    else:
        try:
            if not isinstance(json.loads(out)["warnings"], list):
                fail("GUIDE-SKILL: envelope warnings is not a list")
        except (json.JSONDecodeError, KeyError, TypeError) as exc:
            fail(f"GUIDE-SKILL: envelope warnings unreadable: {exc}")
    out, err, code = run(binary, ["subject", "save", "skillfast", "--name",
                                  "Fast", "--date", "1990-01-01",
                                  "--time", "12:00", "--lat", "45.0",
                                  "--lng", "9.0", "--tz", "Europe/Rome",
                                  "--offline"], env, scratch)
    if code != 0:
        fail(f"GUIDE-SKILL: second save exit {code}: {err.strip()[:200]}")
    out, err, code = run(binary, ["aspects", "-s", "skillfast", "-f",
                                  "json"], env, scratch)
    if code != 0:
        fail(f"GUIDE-SKILL: aspects exit {code}: {err.strip()[:200]}")
    else:
        try:
            if not isinstance(json.loads(out)["aspects"], list):
                fail("GUIDE-SKILL: aspects payload has no aspects list")
        except (json.JSONDecodeError, KeyError, TypeError) as exc:
            fail(f"GUIDE-SKILL: aspects stdout is not JSON: {exc}")
    out, err, code = run(binary, ["call", "DominantsFactory.from_subject",
                                  "--explain", "-f", "json"], env, scratch)
    if code != 0:
        fail(f"GUIDE-SKILL: factory explain exit {code}: {err.strip()[:200]}")
    out, err, code = run(binary, ["call", "DominantsFactory.from_subject",
                                  "-s", "skillada", "-f", "json"], env, scratch)
    if code != 0:
        fail(f"GUIDE-SKILL: factory dispatch exit {code}: {err.strip()[:200]}")
    else:
        try:
            json.loads(out)
        except json.JSONDecodeError as exc:
            fail(f"GUIDE-SKILL: factory dispatch stdout is not JSON: {exc}")
    print("GUIDE-SKILL: checked task recipes and Base coverage refusal")

    # OPTIONS: every upstream spelling has a parser arm; remainder empty.
    try:
        options = json.loads(OPTIONS_CASES.read_text())["options"]
    except (OSError, KeyError, json.JSONDecodeError) as exc:
        fail(f"OPTIONS: options inventory unreadable: {exc}")
        options = []
    main_text = "\n".join(
        path.read_text(encoding="utf-8")
        for path in sorted(CLI_MAIN.parent.rglob("*.rs"))
        if "tests" not in path.parts
    )
    remainder: list[str] = []
    for option in options:
        for spelling in option["names"]:
            for part in spelling.split("/"):
                if f'"{part}"' not in main_text:
                    remainder.append(f"{option['alias']}:{part}")
    if remainder:
        fail(f"OPTIONS: {len(remainder)} upstream spellings without a "
             f"parser arm: {remainder[:10]}")
    print(f"OPTIONS: {len(options)} upstream options accounted, "
          f"remainder={len(remainder)}")

    # ISOLATION: scratch-rooted HOME/XDG only.
    for key in ("HOME", "XDG_CONFIG_HOME", "XDG_DATA_HOME"):
        if not env[key].startswith(str(scratch)):
            fail(f"ISOLATION: {key} escapes the scratch tree: {env[key]}")
    print(f"ISOLATION: scratch-rooted env under {scratch}")

    print(f"failures={len(failures)}")
    for message in failures:
        print(f"FAIL: {message}")
    return 1 if failures else 0


def _have(program: str) -> bool:
    return shutil.which(program) is not None


if __name__ == "__main__":
    sys.exit(main())
