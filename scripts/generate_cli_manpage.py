#!/usr/bin/env python3
"""Generate the native CLI manual from its frozen command registry.

The registry JSON is also checked against the Rust registry by its conformance
suite. This documentation tool imports no application package. The packaging
checker additionally resolves every documented command through a supplied
native binary's help entry point. Per-command flags remain in --help.
"""

from __future__ import annotations

import json
import sys
import textwrap
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
MANPAGE_PATH = ROOT / "cli" / "man" / "man1" / "kerykeion.1"
REGISTRY_PATH = ROOT / "validation/references/reference-cli-registry/cases.json"
OPTIONS_PATH = ROOT / "validation/references/reference-cli-options/cases.json"
WIDTH = 72  # nroff renders at 80 columns; 72 leaves the classic margin

# One gloss per ExitCode member: a code the library gains without a line here
# must fail the gate loudly (KeyError) rather than ship undocumented.
_EXIT_GLOSSES = {
    0: "OK: success.",
    1: "UNEXPECTED: a bug; rerun with --traceback to see it.",
    4: "INVALID_INPUT: a flag or value is wrong; the message names it.",
    5: "KERYKEION_ERROR: the library refused the request.",
    6: "EPHEMERIS: outside ephemeris coverage, or the data files are unusable.",
    7: "NETWORK: GeoNames unreachable.",
    8: "SAMPLING_LIMIT: the series exceeds the sampling ceiling; nothing was computed.",
    9: "WARNINGS_AS_ERRORS: warnings were made fatal by --warnings-as-errors.",
    130: "INTERRUPTED: Ctrl-C.",
}

_EXAMPLES: list[tuple[str, list[str]]] = [
    (
        "Save a subject once, then reuse it everywhere with -s",
        [
            'kerykeion subject save ada --name "Ada Lovelace" --date 1900-12-10 --time 18:00 \\',
            "    --lat 51.5074 --lng -0.1278 --tz Europe/London --offline",
            "kerykeion natal -s ada",
        ],
    ),
    (
        "A terminal gets the text report, a pipe gets JSON - no extra flag",
        [
            "kerykeion natal -s ada | jq -r .sun.sign",
        ],
    ),
    (
        "An SVG wheel, themed, written to a file",
        [
            "kerykeion natal -s ada -f svg -o ada.svg --theme dark",
        ],
    ),
    (
        "A year of transits, as events",
        [
            "kerykeion transits -s ada --from 2026-01-01 --to 2026-12-31 --events",
        ],
    ),
    (
        "Ask the CLI what a flag accepts, read from the library at runtime",
        [
            "kerykeion info literals SiderealMode",
        ],
    ),
    (
        "Judge the install (exit 6 when it is genuinely broken)",
        [
            "kerykeion status --check",
        ],
    ),
]


def esc(text: str) -> str:
    """Escape for roff: backslash and hyphen are request/glyph syntax in man pages."""
    return text.replace("\\", r"\(rs").replace("-", r"\-")


def _prose(text: str) -> list[str]:
    """Wrap escaped prose, neutralising any line that would read as a roff request."""
    # The command docstrings quote flag names reST-style (``--orb``); man has no
    # backtick syntax, and rendering the markers literally would be noise.
    text = text.replace("``", "")
    lines = textwrap.wrap(esc(text), width=WIDTH) or [""]
    return [f"\\&{line}" if line.startswith((".", "'")) else line for line in lines]


def _version() -> str:
    """The CLI's own version, from the file the one-version gate already watches."""
    return tomllib.loads((ROOT / "cli" / "pyproject.toml").read_text(encoding="utf-8"))["project"]["version"]


def registry() -> dict:
    """Combine the immutable v6 registry with the native longitude searches."""
    baseline = json.loads(REGISTRY_PATH.read_text(encoding="utf-8"))
    extension = ROOT / "validation/manifests/longitude-cli.json"
    commands = baseline["commands"]
    index = next(i for i, row in enumerate(commands) if row["path"] == ["sky", "phenomena"])
    commands[index:index] = json.loads(extension.read_text(encoding="utf-8"))["commands"]
    return baseline


def collect_commands() -> list[str]:
    """Return every leaf command in the native registry's declaration order."""
    return [" ".join(command["path"]) for command in registry()["commands"]]


def _command_entry(command: dict) -> list[str]:
    """Render one documented command without importing a parser or engine."""
    return [".TP", f".B {esc('kerykeion ' + ' '.join(command['path']) + ' [flags]')}",
            *_prose(command["summary"])]


_GLOBAL_FLAGS = (
    ("-h, --help", "Show command help and exit."),
    ("-V, --version", "Print the kerykeion-cli version and exit."),
    ("--traceback", "Show expanded native error diagnostics."),
    ("--warnings-as-errors", "Exit 9 when an ephemeris warning or house fallback occurs."),
    ("--backend", "Select libephemeris, the only supported engine."),
    ("--ephe-path", "Legacy search path. No data is downloaded."),
    ("--leb-file", "Existing LEB image for --backend libephemeris."),
)
_KNOWN_ENV = (
    "KERYKEION_BACKEND", "KERYKEION_LEB_MODE", "KERYKEION_EPHE_PATH",
    "LIBEPHEMERIS_MODE", "LIBEPHEMERIS_DATA_DIR", "LIBEPHEMERIS_LEB",
    "LIBEPHEMERIS_PRECISION",
)


def render_manpage() -> str:
    """Render stable roff for the frozen command registry and package version."""
    commands = registry()
    lines: list[str] = []
    add = lines.append

    add(r'.\" Generated by scripts/generate_cli_manpage.py - do not edit.')
    add(r'.\" Regenerate with `python scripts/generate_cli_manpage.py`; add --check to verify.')
    # No date on purpose: a build day is unstable and a release day is a second
    # place the version would have to be kept in step.
    add(f'.TH KERYKEION 1 "" "kerykeion-cli {_version()}" "User Commands"')

    add(".SH NAME")
    add("kerykeion \\- astrology from the terminal")

    add(".SH SYNOPSIS")
    add(".B kerykeion")
    add(".RI [ global\\-flags ]")
    add(".I command")
    add(".RI [ command\\-flags ]")

    add(".SH DESCRIPTION")
    lines += _prose("A native Rust command linked to Kerykeion Core. Save a subject once with kerykeion subject save, then pass -s NAME to commands that use it. A terminal gets text, a pipe gets JSON; -f and -o choose explicit output.")
    add(".PP")
    lines += _prose(
        "The payload always goes to stdout and warnings always to stderr, in every format, so a "
        "piped payload stays clean."
    )
    add(".PP")
    lines += _prose(
        "The calculation engine runs locally without a Python interpreter. Online location lookup requires GeoNames access; supply coordinates and --offline to avoid it. Save a subject "
        "once (kerykeion subject save NAME ...) and pass -s NAME to any command that needs one."
    )

    add(".SH GLOBAL FLAGS")
    add("These go before the command. A bare \\fBkerykeion\\fR prints help and exits 0.")
    for flags, meaning in _GLOBAL_FLAGS:
        add(".TP")
        add(f".B {esc(flags)}")
        lines += _prose(meaning)

    add(".SH COMMANDS")
    lines += _prose(
        "The command list follows the native registry. A command's own flags are "
        "documented by kerykeion <command> --help; kerykeion info lists accepted values."
    )
    group_help = {group["name"]: group["help"] for group in commands["groups"]}
    current_group = None
    for command in commands["commands"]:
        group = command["path"][0] if len(command["path"]) > 1 else None
        if group != current_group:
            if group:
                add(f".SS {esc(group)}")
                lines += _prose(group_help[group])
            elif current_group:
                add(".SS other top-level commands")
            current_group = group
        lines += _command_entry(command)

    add(".SH OUTPUT FORMATS")
    for fmt, meaning in (
        ("text", "the text report (the default on a terminal)"),
        ("json", "the structured model payload (the default in a pipe)"),
        ("xml", "the to_context() document, the compact LLM-oriented serialisation"),
        ("svg", "an SVG chart wheel (chart commands)"),
    ):
        add(".TP")
        add(f".B {esc(fmt)}")
        lines += _prose(meaning)
    add(".PP")
    lines += _prose(
        "Resolution order: -f, then the suffix of -o, then $KERYKEION_CLI_FORMAT, then the "
        "terminal-or-pipe default. --envelope wraps a JSON payload with the version, backend and "
        "warnings for a consumer that only captures stdout."
    )

    add(".PP")
    svg_options = json.loads(OPTIONS_PATH.read_text(encoding="utf-8"))["options"]
    notes, = (option for option in svg_options if option["alias"] == "EphemerisNotesFlag")
    add(".TP")
    add(f".B {esc(', '.join(notes['names']))}")
    lines += _prose(notes["help"] + " The footer is off by default.")

    add(".SH SUBJECT PROFILES")
    lines += _prose(
        "A profile is a small JSON recipe (written 0600, in a 0700 directory: birth data is "
        "personal) under $XDG_CONFIG_HOME/kerykeion/subjects/. subject save writes one; subject "
        "list, subject show, subject path and subject verify inspect it; -s <name> (and -S for a "
        "second subject) reuses it everywhere. A profile is a recipe, never a cached chart: every "
        "read rebuilds the subject, so it cannot go stale across versions."
    )

    add(".SH ENVIRONMENT")
    add(".TP")
    add(".B KERYKEION_CLI_FORMAT")
    lines += _prose("the default output format when -f and -o are absent (text, json, xml or svg).")
    add(".TP")
    add(".B XDG_CONFIG_HOME")
    lines += _prose("root of the profile store; defaults to ~/.config when unset.")
    add(".PP")
    lines += _prose(
        "The ephemeris backend is configured through the environment too; "
        f"{', '.join(_KNOWN_ENV)} select and shape it, and kerykeion status reports "
        "which values are in effect."
    )

    add(".SH FILES")
    add(".TP")
    add(".I $XDG_CONFIG_HOME/kerykeion/subjects/*.json")
    lines += _prose("the stored subject profiles.")

    add(".SH EXIT STATUS")
    lines += _prose("Exit codes are the contract: branch on the code, never on the message text.")
    for code in sorted(set(_EXIT_GLOSSES) | {2}):
        add(".TP")
        add(f".B {code}")
        if code == 2:  # command-line syntax refusal
            lines += _prose("usage: the argument parser rejected the command line.")
        else:
            name, meaning = _EXIT_GLOSSES[code].split(":", 1)
            lines += _prose(f"{name}:{meaning}")

    add(".SH EXAMPLES")
    for caption, commands in _EXAMPLES:
        add(".PP")
        lines += _prose(caption)
        add(".RS 4")
        add(".nf")
        for command in commands:
            add(esc(command))
        add(".fi")
        add(".RE")

    add(".SH SEE ALSO")
    for what, where in (
        ("the flags of one command", "kerykeion <command> --help"),
        ("every value the flags accept", "kerykeion info literals"),
        ("the complete CLI reference", "https://www.kerykeion.net/python-library/docs/v6/cli/"),
        ("the library this command drives", "https://www.kerykeion.net"),
    ):
        add(".TP")
        add(f".B {esc(where)}")
        lines += _prose(what)

    return "\n".join(lines) + "\n"


def main(argv: list[str] | None = None) -> int:
    """Write the page, or with --check fail when the committed one has drifted."""
    check = "--check" in (sys.argv[1:] if argv is None else argv)
    expected = render_manpage()
    if check:
        current = MANPAGE_PATH.read_text(encoding="utf-8") if MANPAGE_PATH.exists() else ""
        if current != expected:
            print(f"FAIL: {MANPAGE_PATH.relative_to(ROOT)} does not match the native command registry")
            print("Regenerate it with: python scripts/generate_cli_manpage.py")
            return 1
        print(
            f"man page OK: {MANPAGE_PATH.relative_to(ROOT)} matches the native command registry ({len(collect_commands())} commands)"
        )
        return 0
    MANPAGE_PATH.parent.mkdir(parents=True, exist_ok=True)
    MANPAGE_PATH.write_text(expected, encoding="utf-8", newline="")  # LF only: the wheel bytes stay reproducible
    print(f"wrote {MANPAGE_PATH.relative_to(ROOT)} ({len(collect_commands())} commands)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
