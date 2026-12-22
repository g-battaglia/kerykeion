# -*- coding: utf-8 -*-
"""External data setup entry point."""

from .download import main
import sys

from kerykeion import _native
from kerykeion.settings.config_constants import DEFAULT_SWEPH_DOWNLOAD_DIR

if __name__ == "__main__":
    _native.data_setup_main(
        argv=sys.argv,
        default_target=DEFAULT_SWEPH_DOWNLOAD_DIR,
        input=sys.stdin,
        output=sys.stdout,
    )
