"""Explicit engine selection for joint source matrices; default retains both.

The local Swiss milestone may execute its original inputs independently of
deferred LibEphemeris comparisons. Reject unknown/empty selections rather than
letting an empty loop pass. No cases, expected values or tolerances change.
"""
import os


def selected_engine_pairs(leb_python, swiss_python):
    """Yield requested source/runtime pairs, with both engines as the default.

    Read KERYKEION_ORACLE_ENGINES as comma separated exact names. No numerical
    units apply. Invalid names or an empty set raise ValueError before testing;
    selecting one engine is a scoped proof, never full two-engine parity.
    """
    names = os.environ.get("KERYKEION_ORACLE_ENGINES", "libephemeris,swisseph").split(",")
    if not names or any(name not in {"libephemeris", "swisseph"} for name in names):
        raise ValueError("oracle engine selection must contain libephemeris and/or swisseph")
    for name, python in (("libephemeris", leb_python), ("swisseph", swiss_python)):
        if name in names:
            yield name, python
