"""
Simple helpers to access chart translation strings.
"""

from __future__ import annotations

from collections.abc import Mapping
from copy import deepcopy as deepcopy
from typing import Any, Optional, TypeVar

from kerykeion import _native

from .translation_strings import LANGUAGE_SETTINGS as LANGUAGE_SETTINGS

T = TypeVar("T")


def load_language_settings(overrides: Optional[Mapping[str, Any]] = None) -> dict[str, dict[str, Any]]:
    """Return the available language settings merged with optional overrides.

    The returned dict is always an independent copy: mutating it never
    affects the module-level defaults or subsequent calls.

    The defaults come from the built-in language packs. Pass ``overrides``
    to change labels for this call.
    """
    return _native.settings_load_language_settings(
        overrides=overrides,
    )


def load_language_pair(
    language: str,
    overrides: Optional[Mapping[str, Any]] = None,
) -> tuple[dict[str, Any], dict[str, Any]]:
    """Return ``(selected_language_data, english_fallback_data)`` for one chart.

    Unlike :func:`load_language_settings` (which deep-copies the whole ~10-language
    table on every call), this materializes only the two language blocks a chart
    actually needs — the requested ``language`` and the English fallback — so it
    is far cheaper. Both returned blocks are always fresh copies, never live
    references into ``LANGUAGE_SETTINGS``: like the twin function, a caller
    mutating the result must not be able to poison the process-wide translation
    defaults.

    The override shape and merge semantics match :func:`load_language_settings`
    (overrides keyed by language code, optionally wrapped under ``language_settings``).
    """
    return _native.settings_load_language_pair(
        language=language,
        overrides=overrides,
    )


def get_translations(
    value: str,
    default: T,
    *,
    language: Optional[str] = None,
    language_dict: Optional[Mapping[str, Any]] = None,
    fallback_dict: Optional[Mapping[str, Any]] = None,
) -> T:
    """Fetch a translation by dot-separated key, falling back to English when missing.

    Args:
        value: Dot-separated key path (e.g., "planets.Sun").
        default: Value returned if key is missing in both language and English.
        language: Two-letter language code (e.g., "IT", "FR"). Ignored if language_dict is set.
        language_dict: Explicit language mapping to use instead of the built-in settings.
        fallback_dict: Explicit fallback mapping consulted before the built-in English
            defaults. Lets a caller resolve a key against a primary and a (normalized)
            fallback language in a single call — e.g. ``ChartDrawer`` passes its
            selected-language and English model dumps — instead of two stacked calls.
    """
    return _native.settings_get_translations(
        path=value,
        default=default,
        language=language,
        explicit=language_dict,
        fallback=fallback_dict,
    )


__all__ = ["get_translations", "load_language_pair", "load_language_settings"]
