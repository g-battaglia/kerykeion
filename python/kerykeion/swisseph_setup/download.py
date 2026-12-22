"""External data setup utility.

These files are licensed under AGPL-3.0 by Astrodienst AG. If you use them,
the Swiss Ephemeris license terms apply to those files (not Kerykeion's).

The utility obtains files from the publisher's repository
(https://github.com/aloistr/swisseph). The files are separate from the
LibEphemeris data used by Kerykeion. Installing them does not change engines.
"""

from __future__ import annotations

import argparse
import logging
import shutil
import sys
import urllib.error
import urllib.request
from pathlib import Path

# Single source of truth for the directory ephemeris_backend auto-detects
# (from config_constants, NOT ephemeris_backend: this script must not trigger
# backend detection at import time).
from kerykeion import _native
from kerykeion.settings.config_constants import DEFAULT_SWEPH_DOWNLOAD_DIR

logger = _native.data_setup_logger()


def download_swisseph_data(target: Path, *, skip_asteroids: bool = False) -> dict:
    """Download the external data files to *target*.

    Returns a dict with:

    - ``main``: paths of the main ephemeris files downloaded by this call.
    - ``asteroids``: **always empty.** Asteroid/TNO ``.se1`` files are not
      auto-downloadable (manual mirror only), so they are merely *detected*.
      Ones already on disk land in ``existing``; missing ones only produce
      manual-download instructions on stdout.
    - ``existing``: files that were already present (main and asteroid alike).
    - ``failed``: files that could not be downloaded.
    """
    return _native.data_setup_download(
        target=target,
        skip_asteroids=skip_asteroids,
        output=sys.stdout,
    )


def main() -> None:
    """Download external data files with license confirmation."""
    return _native.data_setup_main(
        argv=sys.argv,
        default_target=DEFAULT_SWEPH_DOWNLOAD_DIR,
        input=sys.stdin,
        output=sys.stdout,
    )
