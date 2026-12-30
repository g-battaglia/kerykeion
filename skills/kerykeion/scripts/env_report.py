#!/usr/bin/env python3
"""Report v7 configuration and test local LEB coverage without network access.

This diagnostic does not change installed data. It reports import and calculation
errors in its output rather than using the exit code as an installation gate.
"""

from __future__ import annotations

import os
import sys

# Report presence, not the contents of user-specific paths or account names.
SETTINGS = (
    "KERYKEION_BACKEND", "KERYKEION_LEB_MODE", "LIBEPHEMERIS_PRECISION",
    "LIBEPHEMERIS_NETWORK_POLICY", "LIBEPHEMERIS_LEB_READER",
)
PATHS = ("KERYKEION_LEB_FILE", "LIBEPHEMERIS_LEB", "LIBEPHEMERIS_DATA_DIR")


def main() -> None:
    """Record the caller's configuration before selecting the stricter probe mode."""
    print("=== Kerykeion environment report ===")
    print(f"Python: {sys.version.split()[0]}")
    for key in SETTINGS:
        print(f"{key} = {os.environ[key]!r}" if key in os.environ else f"{key} = unset")
    for key in PATHS:
        print(f"{key} = {'set' if key in os.environ else 'unset'}")

    requested = os.environ.get("KERYKEION_LEB_MODE")
    os.environ["KERYKEION_LEB_MODE"] = "leb"
    os.environ["LIBEPHEMERIS_NETWORK_POLICY"] = "sealed"
    try:
        import kerykeion
        from kerykeion.ephemeris_backend import ephe, ephemeris_session
        from kerykeion.ephemeris_backend.backend import VALID_LEB_MODES
    except Exception as error:
        print(f"Import failed: {type(error).__name__}: {str(error)[:300]}")
        return

    print(f"kerykeion: {kerykeion.__version__}")
    print(f"Backend: {kerykeion.BACKEND_NAME} (native SDK {ephe.__version__})")
    if requested is not None and requested.strip().lower() not in VALID_LEB_MODES:
        print(f"WARNING: invalid KERYKEION_LEB_MODE; valid values: {', '.join(VALID_LEB_MODES)}")
    print("The probes require local LEB, not the default offline planetary fallback.")
    print("A failed 1600 probe is expected with only Base data; it does not diagnose other modes.")
    # Probe the Sun directly. A whole chart would also test unrelated bodies
    # and emit a cascade of warnings for the intentionally out-of-range date.
    for year in (1850, 2024, 2149, 1600):
        try:
            jd = ephe.julday(year, 6, 15, 12.0)
            with ephemeris_session() as flags:
                position, _ = ephe.calc_ut(jd, ephe.SUN, flags)
            print(f"year {year}: OK Sun longitude {position[0]:.6f} degrees")
        except Exception as error:
            # Keep independent years visible even if one lookup fails.
            message = str(error).replace("\n", " ")[:160]
            print(f"year {year}: FAIL {type(error).__name__}: {message}")


if __name__ == "__main__":
    main()
