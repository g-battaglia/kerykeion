# -*- coding: utf-8 -*-
"""
This is part of Kerykeion (C) 2025 Giacomo Battaglia
"""


from kerykeion import _native as _native


class KerykeionException(Exception):
    """
    Custom Kerykeion Exception
    """

    def __init__(self, message):
        """
        Initialize a new KerykeionException.

        Args:
            message: The error message to be displayed.
        """
        Exception.__init__(self, message)
