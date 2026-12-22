"""Retained source/error helpers for the independent catalog test groups.

Report private-builder, operator, allocation and lifetime subjects were removed
with their host policies. Public canonical report controls live in test_installed_report.
"""

import subprocess

from oracle_inputs import oracle_repository

PIN = "f7608a1dee404afc16a440e4bf565eeeec46bcbd"


def pinned(path):
    return subprocess.check_output(
        ["git", "-C", str(oracle_repository()), "show", f"{PIN}:{path}"], text=True
    )



def envelope(function):
    try:
        return ("return", function())
    except Exception as error:
        return (
            "error",
            type(error).__name__,
            str(error),
            error.args,
            getattr(error, "__notes__", None),
            error.__suppress_context__,
            None
            if error.__cause__ is None
            else (type(error.__cause__).__name__, str(error.__cause__)),
            None
            if error.__context__ is None
            else (type(error.__context__).__name__, str(error.__context__)),
        )
