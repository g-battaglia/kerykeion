"""
Kerykeion Utilities Module

This module provides utility functions for astrological calculations including:
- Zodiac position conversions and validations
- House position determinations
- Lunar phase calculations
- Angular mathematics (circular mean, sorting)
- Date/time conversions (Julian Day)
- SVG processing utilities

Author: Giacomo Battaglia
Copyright: (C) 2025 Kerykeion Project
License: AGPL-3.0
"""

from kerykeion import _native


from kerykeion.schemas import (
    KerykeionPointModel,
    KerykeionException,
    ZodiacSignModel,
    AstrologicalSubjectModel,
    LunarPhaseModel,
    CompositeSubjectModel,
    PlanetReturnModel,
    ZodiacType,
)
from kerykeion.schemas.literals import (
    LunarPhaseEmoji,
    LunarPhaseName,
    LunarPhaseStage,
    PointType,
    AstrologicalPoint,
    Houses,
)
from typing import Any, Optional, Sequence, Union, cast as cast, get_args
from logging import DEBUG, INFO, WARNING, ERROR, CRITICAL, basicConfig, getLogger
import math
import re
from datetime import datetime, timedelta, timezone, tzinfo as _tzinfo
from zoneinfo import ZoneInfo, ZoneInfoNotFoundError


logger = _native.utility_logger()


# Control characters illegal in XML 1.0 even when escaped (everything below
# 0x20 except tab/LF/CR, plus DEL/0x7F). Shared by the XML context serializer
# and the ASCII report generator so untrusted free-text fields (name/city/
# nation) cannot smuggle ESC/BEL/OSC terminal-control sequences or produce a
# document a conforming XML parser rejects.


def strip_illegal_control_chars(value) -> str:
    """Drop XML-1.0-illegal / terminal-control characters from a stringified value."""
    return _native.utility_strip_controls(value=value)



# =============================================================================
# CONSTANTS AND MAPPINGS
# =============================================================================


HOUSE_FIELD_NAMES: tuple[str, ...] = (
    "first_house", "second_house", "third_house", "fourth_house",
    "fifth_house", "sixth_house", "seventh_house", "eighth_house",
    "ninth_house", "tenth_house", "eleventh_house", "twelfth_house",
)

# =============================================================================
# LOGGING UTILITIES
# =============================================================================


def setup_logging(level: str) -> None:
    """
    Configure the root logger for consistent formatting across the library.

    Args:
        level: Logging level as string (debug, info, warning, error, critical).
               Case-insensitive. Defaults to INFO if invalid.
    """
    return _native.utility_setup_logging(level=level)


# =============================================================================
# ZODIAC AND POINT UTILITIES
# =============================================================================


def normalize_zodiac_type(value: str) -> ZodiacType:
    """
    Normalize a zodiac type string to its canonical representation.

    Handles case-insensitive matching and legacy formats like "tropic" or "Tropic",
    automatically converting them to the canonical forms "Tropical" or "Sidereal".

    Args:
        value: Input zodiac type string (case-insensitive).

    Returns:
        ZodiacType: Canonical zodiac type ("Tropical" or "Sidereal").

    Raises:
        ValueError: If `value` is not a recognized zodiac type.

    Examples:
        >>> normalize_zodiac_type("tropical")
        'Tropical'
        >>> normalize_zodiac_type("Tropic")
        'Tropical'
        >>> normalize_zodiac_type("SIDEREAL")
        'Sidereal'
    """
    return _native.utility_normalize_zodiac_type(value=value)


def get_number_from_name(name: AstrologicalPoint) -> int:
    """
    Convert an astrological point name to its corresponding numerical identifier.

    Args:
        name: The name of the astrological point

    Returns:
        The numerical identifier used in ephemeris calculations

    Raises:
        KerykeionException: If the name is not recognized
    """
    return _native.utility_get_number_from_name(name=name)


def get_kerykeion_point_from_degree(
    degree: Union[int, float],
    name: Union[AstrologicalPoint, Houses],
    point_type: PointType,
    speed: Optional[float] = None,
    declination: Optional[float] = None,
    magnitude: Optional[float] = None,
    ecliptic_latitude: Optional[float] = None,
) -> KerykeionPointModel:
    """
    Create a KerykeionPointModel from a degree position.

    Args:
        degree: The degree position (0-360, negative values are converted to positive)
        name: The name of the celestial point or house
        point_type: The type classification of the point
        speed: The velocity/speed of the celestial point in degrees per day (optional)
        declination: The declination of the celestial point in degrees (optional)
        magnitude: The apparent visual magnitude for fixed stars (optional)
        ecliptic_latitude: The ecliptic latitude of the body in degrees (optional)

    Returns:
        A KerykeionPointModel with calculated zodiac sign, position, and properties

    Raises:
        KerykeionException: If degree is non-finite (NaN or infinite). Any finite
            degree (negative or >= 360) is wrapped into [0, 360), not rejected.
    """
    return _native.utility_get_kerykeion_point_from_degree(
        degree=degree,
        name=name,
        point_type=point_type,
        speed=speed,
        declination=declination,
        magnitude=magnitude,
        ecliptic_latitude=ecliptic_latitude,
    )


# =============================================================================
# HOUSE UTILITIES
# =============================================================================


def is_point_between(
    start_angle: Union[int, float],
    end_angle: Union[int, float],
    candidate: Union[int, float],
    *,
    allow_reflex: bool = False,
) -> bool:
    """
    Check if a candidate angle lies on the clockwise arc from start to end angle.

    The arc is start-inclusive and end-exclusive: a candidate exactly on
    ``start`` belongs to the arc, one exactly on ``end`` does not.

    Args:
        start_angle: Starting angle in degrees
        end_angle: Ending angle in degrees
        candidate: Angle to check
        allow_reflex: When False (default) a span exceeding 180° is rejected with
            a ``KerykeionException`` (quadrant house systems never produce one).
            Set True to accept reflex arcs (> 180°), as needed by non-quadrant
            house systems (e.g. 'H' Horizon) whose cusps can span more than 180°.

    Returns:
        True if candidate is on the clockwise arc from start to end

    Raises:
        KerykeionException: If the arc exceeds 180° and ``allow_reflex`` is False
    """
    return _native.utility_is_point_between(
        start=start_angle,
        end=end_angle,
        candidate=candidate,
        allow_reflex=allow_reflex,
    )


def normalize_degree(angle: Union[int, float]) -> float:
    """Normalize an angle to the range [0, 360).

    Args:
        angle (int | float): The input angle in degrees.

    Returns:
        float: The normalized angle in the range [0, 360), or NaN unchanged when
            the input is NaN - see the note below on why it is not turned into 0.
    """
    return _native.utility_normalize_degree(angle=angle)


#: How far the twelve widths may miss a full circle and still count as covering
#: it once. Windings are 360 degrees apart, so anything short of a degree is
#: float noise rather than another turn.


#: Two longitudes closer than this are the same point: a thousandth of a
#: milliarcsecond, far below anything an ephemeris resolves or a wheel can draw.
#: It is the tolerance behind three separate questions that are really one — is
#: this point ON that cusp, are these two cusps the same cusp, is this angle its
#: own cusp — and they had three copies of the number between them.
ON_CUSP_TOLERANCE_DEGREES = 1e-9

#: Which cusp each angle IS, zero-based, in the systems that put it on one.
#:
#: Not a convention and not a lookup table of house-system identifiers kept
#: somewhere and left to rot: it is which cusp a chart's own numbers put the
#: angle on, and it is used only where that chart actually did. Quadrant systems
#: say yes for all four; equal houses say yes for the Ascendant and Descendant
#: only; whole sign, Morinus and meridian say no for one or both pairs, and there
#: the angle is a point of its own that can legitimately fall in a neighbouring
#: house.
ANGLE_CUSP_INDEX: dict[str, int] = {
    "ascendant": 0,
    "imum_coeli": 3,
    "descendant": 6,
    "medium_coeli": 9,
}


def house_spans(cusps: Sequence[float]) -> tuple[list[float], list[bool]]:
    """The twelve house widths, and which of them run against their own frame.

    Above roughly 67 degrees a Campanus, Regiomontanus, Sunshine, Polich/Page or
    APC chart puts its cusps in *descending* order, and a horizon chart does it
    on the equator: the houses genuinely run backwards through the signs. Read
    forwards, each house then measures some 354 degrees instead of 6, the twelve
    of them wind round the wheel eleven times instead of once, and everything
    that draws or centres on that span lands on the far side of the chart from
    the house it names.

    The direction belongs to the whole set and cannot be decided pair by pair.
    Reading each pair's shorter arc would answer a different question - one about
    two cusps rather than about twelve - and would have no way to tell a house
    that is genuinely wide from one that is being read backwards. Twelve widths
    cover the circle exactly once in whichever direction the houses run, so the
    total is what tells the two apart: 360 one way, 3960 the other.

    (Houses close on 180 degrees but do not pass it: the widest found by sweeping
    every system to 89.9 degrees of latitude is 179.995, under APC at 86N. The
    sibling reader get_planet_house relies on that, and this is the measurement
    behind it.)

    A third case has neither total. Polich/Page inside the polar circle returns
    cusps that are not ordered at all: at 70N the first runs backwards while the
    next five run forwards, so houses 1 and 2 overlap and no direction can make
    twelve wedges tile a circle. The chart is degenerate rather than reversed,
    and the least bad reading is to hold each wedge to its shorter arc: they
    still overlap, because the cusps do, but no single one swallows the wheel.

    Counted over 32,844 charts — all 23 systems, half a degree of latitude at a
    time, four times of day — six systems reverse outright (Campanus, horizon,
    Sunshine, Regiomontanus, Polich/Page, APC) and two go degenerate: Polich/Page
    again, and Sunshine/alt, which never reverses at all.

    Args:
        cusps: The twelve cusp positions, in house order, in any angular frame.

    Returns:
        The twelve widths, and for each the flag saying it was measured against
        the direction of the frame it was given.
    """
    return _native.utility_house_spans(cusps=cusps)


def angular_separation(first_degree: float, second_degree: float) -> float:
    """How far apart two longitudes are, the short way round, in [0, 180]."""
    return _native.utility_angular_separation(first=first_degree, second=second_degree)


def angle_is_its_cusp(angle_degree: float, cusps: Sequence[float], cusp_index: int) -> bool:
    """Does this chart put this angle exactly on the cusp it shares a number with?

    Asked of the chart's own numbers rather than of a list of house-system
    identifiers: a system either lands the angle on that cusp or it does not, and
    the two longitudes say which without anyone having to maintain a table.

    ``cusp_index`` is the cusp's own index, zero-based — 0 for the Ascendant, 3
    for the Imum Coeli, 6 for the Descendant, 9 for the Midheaven, exactly as
    :data:`ANGLE_CUSP_INDEX` gives them.
    """
    return _native.utility_angle_is_its_cusp(
        angle_degree=angle_degree,
        cusps=cusps,
        cusp_index=cusp_index,
        tolerance=ON_CUSP_TOLERANCE_DEGREES,
    )


def angle_house_identities(
    cusps: Sequence[float], ascendant: float, medium_coeli: float
) -> dict[str, Houses]:
    """Which house each angle opens, for the angles this chart puts on a cusp.

    An angle that IS a cusp opens that house, and the chart knows which cusp each
    angle is at the moment the cusps are computed — so it says so, instead of
    handing the longitude back to a reader that has to find it again. The reader
    cannot always succeed: above the polar circle several systems crowd cusps onto
    one longitude, and Sunshine at 74.25 degrees north puts the second through the
    sixth on 316.971024. The Imum Coeli IS the fourth cusp there, bit for bit, and
    scanning twelve identical numbers answers with the earliest of them — the
    third house, in the report and in the context both.

    Nothing here invents an identity that the chart does not have. Whole sign,
    equal, Morinus and meridian charts put one or both pairs of angles off their
    numbered cusps, and for those this returns nothing and the shared reader
    answers, which is what those systems mean.

    The Descendant and the Imum Coeli are derived as the antipodes of the
    Ascendant and the Midheaven, the same way every factory derives them, so the
    identity is decided on the value the chart will actually carry.

    Args:
        cusps: The twelve cusp positions, in house order.
        ascendant: The Ascendant's longitude, as the ephemeris returned it.
        medium_coeli: The Midheaven's longitude, as the ephemeris returned it.

    Returns:
        A mapping from angle field name to the house it opens, holding only the
        angles this chart places on their own cusp. Empty for a chart that places
        none of them.
    """
    return _native.utility_angle_house_identities(
        cusps=cusps,
        ascendant=ascendant,
        medium_coeli=medium_coeli,
        indices=ANGLE_CUSP_INDEX,
        tolerance=ON_CUSP_TOLERANCE_DEGREES,
    )


def cusps_are_a_house_division(cusps: Sequence[float]) -> bool:
    """Do these twelve arcs divide the circle into twelve houses?

    Asked of :func:`house_spans`, which is the library's answer to which way the
    ring runs, rather than counted here a second time.

    Covering the circle is necessary and not sufficient: a house of zero width
    adds nothing to the total, so twelve arcs can sum to 360 with two of the cusps
    on the same longitude. That is not a division into twelve houses — no point
    can ever be in a house that has no width — and it is the shape behind every
    angle filed in the wrong house.
    """
    return _native.utility_cusps_are_a_house_division(
        cusps=cusps,
        tolerance=ON_CUSP_TOLERANCE_DEGREES,
    )


def coincident_cusp_groups(cusps: Sequence[float]) -> list[list[int]]:
    """The sets of house numbers whose cusps stand on the same longitude.

    House numbers are one-based, as a reader of a chart counts them. A chart whose
    twelve cusps are twelve distinct longitudes — every ordinary chart — returns an
    empty list, which is what makes this safe to carry on every subject.

    Grouping is by single linkage: a cusp joins a group when it coincides with any
    member. At a tolerance of a thousandth of a milliarcsecond the distinction from
    strict equivalence is theoretical, and the question being asked — which houses
    have no width — is answered the same way either round.
    """
    return _native.utility_coincident_cusp_groups(
        cusps=cusps,
        tolerance=ON_CUSP_TOLERANCE_DEGREES,
    )


def get_planet_house(planet_degree: Union[int, float], houses_degree_ut_list: list) -> Houses:
    """
    Determine which house contains a planet based on its degree position.

    Args:
        planet_degree: The planet's position in degrees (0-360)
        houses_degree_ut_list: List of house cusp degrees

    Returns:
        The house name containing the planet

    Raises:
        ValueError: If the planet's position doesn't fall within any house range
    """
    return _native.utility_get_planet_house(
        planet_degree=planet_degree,
        cusps=houses_degree_ut_list,
        tolerance=ON_CUSP_TOLERANCE_DEGREES,
    )


def get_house_name(house_number: int) -> Houses:
    """
    Convert a house number to its corresponding house name.

    Args:
        house_number: House number (1-12)

    Returns:
        The house name

    Raises:
        ValueError: If house_number is not in range 1-12
    """
    return _native.utility_get_house_name(house_number=house_number)


def get_house_number(house_name: Houses) -> int:
    """
    Convert a house name to its corresponding house number.

    Args:
        house_name: The house name

    Returns:
        House number (1-12)

    Raises:
        ValueError: If house_name is not recognized
    """
    return _native.utility_get_house_number(house_name=house_name)


def get_houses_list(
    subject: Union[AstrologicalSubjectModel, CompositeSubjectModel, PlanetReturnModel],
) -> list[KerykeionPointModel]:
    """
    Get a list of house objects in order from the subject.

    Args:
        subject: The astrological subject containing house data

    Returns:
        List of KerykeionPointModel objects representing the houses
    """
    return _native.report_subject_collection(subject=subject, field="houses_names_list")


def get_available_astrological_points_list(subject: AstrologicalSubjectModel) -> list[KerykeionPointModel]:
    """
    Get a list of active astrological point objects from the subject.

    Args:
        subject: The astrological subject containing point data

    Returns:
        List of KerykeionPointModel objects for all active points
    """
    return _native.report_subject_collection(subject=subject, field="active_points")


def find_common_active_points(
    first_points: list[AstrologicalPoint], second_points: list[AstrologicalPoint]
) -> list[AstrologicalPoint]:
    """
    Find astrological points that appear in both input lists.

    Args:
        first_points: First list of astrological points
        second_points: Second list of astrological points

    Returns:
        List of points common to both input lists (without duplicates),
        preserving the conventional astrological order of ``first_points``
        (Sun, Moon, Mercury, ...) rather than sorting alphabetically — so a
        dual chart's active_points read in the same order as a single chart's.
    """
    return _native.aspect_common_points(first=first_points, second=second_points)


# =============================================================================
# LUNAR PHASE UTILITIES
# =============================================================================


# The name windows are CENTRED on the event they name, and each is exactly as
# wide as the name it replaces already was under the 28-bin scheme — only its
# position moved.
#
# The 1-28 lunation day is a bin index: bin 1 is [0°, 12.857°), so the old
# name lookup gave "New Moon" to the twelve and a half degrees that FOLLOW the
# conjunction and nothing before it, "Full Moon" to bin 14 = [167.143°, 180°)
# which ENDS at the opposition, and three bins each to the quarters, likewise
# offset. The measured cost: on the 365 historically-verified syzygies of
# tests/core/test_moon_phase_historical_verification.py, 95 instants carried
# the wrong name — a minute after the exact full moon the chart read "Waning
# Gibbous" beside an illumination of 100%.
#
# Half of one bin either side of the syzygies (12.857° in total, bin 1's width)
# and one and a half bins either side of the quarters (38.571° in total, the
# width of bins 7-9), so no window grew or shrank: 14.29% of the circle answers
# with a different name than it did, and the four events sit at the centre of
# the window that names them.
def lunar_phase_name_from_degrees(degrees: float) -> tuple[LunarPhaseName, LunarPhaseEmoji]:
    """
    Name and emoji of the lunar phase for a Sun-Moon separation.

    The eight windows are centred on the events they name: a separation within
    half a bin of 0° or 180° is a New or Full Moon, one within one and a half
    bins of 90° or 270° is a quarter, and the four intermediate names hold the
    rest. So a minute either side of an exact syzygy reads the same, which is
    what an ephemeris, an almanac and the illumination percentage all say.

    This is the source the name comes from. The 1-28 lunation day
    (:func:`get_moon_phase_name_from_phase_int`) is a coarser, offset partition
    of the same circle and is kept only for callers that have the integer and
    not the degrees.

    Args:
        degrees: Anti-clockwise separation Moon - Sun, in degrees. Any real
            number: it is reduced modulo 360 first.

    Returns:
        A ``(name, emoji)`` pair.
    """
    return _native.utility_lunar_phase_name_from_degrees(degrees=degrees)


def lunar_major_phase_from_degrees(degrees: float) -> LunarPhaseName:
    """
    The nearest of the four major phases to a Sun-Moon separation.

    Unlike :func:`lunar_phase_name_from_degrees`, which can answer with any of
    the eight names, this always answers New Moon, First Quarter, Full Moon or
    Last Quarter — the quarter of the cycle the moment belongs to.

    Args:
        degrees: Anti-clockwise separation Moon - Sun, in degrees.

    Returns:
        One of the four major phase names.
    """
    return _native.utility_lunar_major_phase_from_degrees(degrees=degrees)


def lunar_stage_from_degrees(degrees: float) -> LunarPhaseStage:
    """
    Whether the Moon is waxing or waning at a given Sun-Moon separation.

    Args:
        degrees: Anti-clockwise separation Moon - Sun, in degrees.

    Returns:
        ``"waxing"`` on [0°, 180°) — the light is growing — and ``"waning"``
        on [180°, 360°).
    """
    return _native.utility_lunar_stage_from_degrees(degrees=degrees)


def get_moon_emoji_from_phase_int(phase: int) -> LunarPhaseEmoji:
    """
    Get the emoji representation of a lunation day.

    APPROXIMATE, and kept only for callers that hold the 1-28 integer and not
    the separation in degrees. The bins are offset from the events: bin 1 begins
    at the conjunction instead of straddling it and bin 14 ends at the
    opposition, so a full moon can land one bin past 🌕. Anything that has the
    degrees must call :func:`lunar_phase_name_from_degrees`, which is what
    :func:`calculate_moon_phase` does.

    Args:
        phase: The lunation day (1-28)

    Returns:
        The emoji for that lunation day, to a resolution of 12.857°

    Raises:
        KerykeionException: If phase is outside valid range
    """
    return _native.utility_get_moon_emoji_from_phase_int(phase=phase)


def get_moon_phase_name_from_phase_int(phase: int) -> LunarPhaseName:
    """
    Get the name of a lunar phase from its lunation day.

    APPROXIMATE, and kept only for callers that hold the 1-28 integer and not
    the separation in degrees — see :func:`get_moon_emoji_from_phase_int` for
    why the two disagree near an event. Anything that has the degrees must call
    :func:`lunar_phase_name_from_degrees`.

    Args:
        phase: The lunation day (1-28)

    Returns:
        The name for that lunation day, to a resolution of 12.857°

    Raises:
        KerykeionException: If phase is outside valid range
    """
    return _native.utility_get_moon_phase_name_from_phase_int(phase=phase)


def validate_latitude(latitude: float) -> float:
    """
    Validate that a latitude lies within the geometrically-possible range.

    Returns the latitude UNCHANGED when valid. Unlike
    :func:`check_and_adjust_polar_latitude`, this does NOT clamp polar latitudes
    to the ±66° house-stability limit: the real observer latitude must survive
    into the persisted model, into the topocentric observer (``set_topo``), and
    into every house system that is defined at all latitudes (Whole Sign,
    Equal, Porphyry, Morinus, Meridian/axial, …). A house system that is
    undefined there is substituted *locally* at the house call — see
    :func:`kerykeion.ephemeris_backend.backend.houses_ex2_with_polar_fallback`.

    Args:
        latitude: The latitude value to validate.

    Returns:
        The latitude value unchanged.

    Raises:
        KerykeionException: If the latitude is geometrically impossible
            (outside [-90, 90]) — a corrupt/mistyped value, not a polar one.
    """
    return _native.utility_validate_latitude(latitude=latitude)


def validate_longitude(longitude: float) -> float:
    """Validate a geographic longitude without wrapping or clamping it.

    Args:
        longitude: Longitude in degrees, east positive.

    Returns:
        The longitude unchanged.

    Raises:
        KerykeionException: If the longitude is non-finite or outside
            the geometrically valid [-180, 180] interval.
    """
    return _native.utility_validate_longitude(longitude=longitude)


def check_and_adjust_polar_latitude(latitude: float) -> float:
    """
    Clamp a polar latitude to the ±66° limit for house-calculation stability.

    NARROW USE ONLY. This is no longer the general fallback for a quadrant house
    system inside the polar circle: moving the observer keeps the house count but
    reports cusps for a place the subject was not born in, so the house call now
    substitutes a system that IS defined at every latitude (see
    :func:`kerykeion.ephemeris_backend.backend.houses_ex2_with_polar_fallback`, whose
    default ``polar_strategy`` does exactly that) and records the substitution.

    The clamp survives only where substitution is impossible because the output
    shape itself is what the caller needs: the 36 Gauquelin sector cusps have no
    12-cusp equivalent, so that call opts back in explicitly. It must NOT be used
    to sanitise the observer latitude globally: doing so corrupts the persisted
    latitude, shifts the topocentric observer, and wrongly translates the cusps of
    house systems that ARE defined at every latitude. Use
    :func:`validate_latitude` for plain range validation.

    Args:
        latitude: The original latitude value

    Returns:
        The adjusted latitude value, clamped between -66° and 66°

    Raises:
        KerykeionException: If the latitude is geometrically impossible
            (outside [-90, 90]) — a corrupt/mistyped value, not a polar one.
    """
    return _native.utility_check_and_adjust_polar_latitude(latitude=latitude)


def resolve_sect_is_diurnal(subject: Any) -> bool:
    """Sect (day/night) of a subject-like model, defaulting to day.

    ``is_diurnal`` may be absent (hand-built objects) or ``None`` (midpoint
    composites, which have no single sky). Both must resolve to the day-chart
    default: sect consumers historically used ``getattr(subject,
    "is_diurnal", True)``, and when the field became a declared
    ``Optional[bool]`` a bare ``bool(None)`` would silently flip those charts
    to the night branch (changing e.g. the Part of Fortune formula).
    """
    return _native.dominants_sect(subject=subject)


def resolve_subject_birth_datetime(subject: Any) -> datetime:
    """Local (naive) birth/anchor datetime of a subject-like model.

    ``AstrologicalSubjectModel`` carries split ``year/month/day/hour/minute``
    components; ``PlanetReturnModel`` and ``CompositeSubjectModel`` don't
    (getattr on them would raise a raw AttributeError), but a return or
    Davison chart is still a real moment in time — fall back to their local
    ISO timestamp. A midpoint composite carries neither and is rejected:
    it has no single moment for a time-lord timeline to anchor to.

    Raises:
        KerykeionException: When the subject has no usable moment or its
            fields cannot be parsed into one.
    """
    return _native.calendar_subject_birth(subject=subject)


def resolve_subject_local_now(subject: Any) -> datetime:
    """Current wall-clock time in the subject's own timezone, as a naive datetime.

    Time-lord timelines (profections, firdaria) are built from the subject's
    *local* birth moment, so "which period contains today" must compare
    against today in that same local frame — using the server's clock frame
    would shift period boundaries by up to a day. Falls back to UTC when the
    subject carries no usable timezone.
    """
    return _native.timezone_subject_now(subject=subject)


# ── Proleptic-Gregorian civil-date helpers (BCE-safe) ────────────────────────
# Python's datetime/date stop at year 1, but supported subjects reach deep
# BCE (astronomical numbering: 0 = 1 BCE). Time-lord timelines therefore do
# their date arithmetic on Julian Days via the ephemeris backend, which is
# calendar-exact and unbounded, and only FORMAT dates as ISO strings.



def format_astronomical_iso_date(year: int, month: int, day: int) -> str:
    """``YYYY-MM-DD`` with astronomical year numbering (0 = 1 BCE, -1 = 2 BCE)."""
    return _native.calendar_date(year=year, month=month, day=day)


# JD of 0001-01-01 00:00 proleptic Gregorian — the seam of the engine's
# calendar convention (verified against ephe.julday(1, 1, 1, 0.0, GREG_CAL)).



def civil_leap_year(year: int) -> bool:
    """Leap rule in the engine's calendar convention for ``year``.

    Mirrors the subject factory's asymmetry: ``year < 1`` dates are
    Julian-calendar (leap every fourth astronomical year, century years
    included), ``year >= 1`` is proleptic Gregorian.
    """
    return _native.calendar_leap(year=year)


def jd_to_iso_date(jd: float) -> str:
    """ISO date of a Julian Day in the engine's calendar convention (BCE-safe).

    Instants before 1 CE format as Julian-calendar dates, from 1 CE on as
    proleptic Gregorian — the same asymmetry the subject factory applies to
    its inputs, so a timeline's boundary dates and the chart's own dates
    share one convention. A timeline crossing 1 CE shows the calendar seam
    (Julian labels run about two days ahead there); the seam belongs to the
    convention, not to the arithmetic.
    """
    return _native.calendar_jd_date(jd=jd)


def jd_to_iso_datetime(jd: float) -> str:
    """ISO datetime (second resolution) of a Julian Day, BCE-safe.

    Same calendar convention as :func:`jd_to_iso_date`. The instant is
    rounded half-up to the whole second (a half-second nudge before the
    floor), so boundaries computed as fractional Julian Days serialize to
    the very instant a same-grid selection compares against.
    """
    return _native.calendar_jd_datetime(jd=jd)


def civil_jd(year: int, month: int, day: int, hour: float = 0.0) -> float:
    """Julian Day of a civil moment in the engine's calendar convention (BCE-safe).

    Mirrors the subject factory's asymmetric convention: components with
    ``year < 1`` are Julian-calendar dates (every BCE date predates the
    Gregorian reform), ``year >= 1`` is proleptic Gregorian. A single fixed
    calendar here would anchor a BCE timeline days away from the chart's
    own instant (six days at year -562).

    The backend's ``julday`` also normalizes overflowing components the way
    civil calendars do — February 29 of a common year rolls to March 1 —
    which is exactly the anniversary convention the time-lord techniques use.
    """
    return _native.calendar_civil_jd(year=year, month=month, day=day, hour=hour)


def parse_astronomical_iso_moment(value: str) -> tuple[int, int, int, float]:
    """Parse a timezone-naive ISO date/datetime, astronomical years included.

    ``datetime.fromisoformat`` rejects the astronomical year numbering
    (``-0550-10-07``) the engine itself emits for BCE moments, so target
    dates for the time-lord techniques go through this parser instead.
    Returns ``(year, month, day, hour_float)`` with seconds folded into the
    hour fraction. Timezone-aware values are rejected: the techniques
    compare in the subject's local civil frame, and an explicit offset
    would silently name a different instant.

    Raises:
        KerykeionException: On unparseable input, out-of-range components,
            or a timezone-aware value.
    """
    return _native.calendar_parse(value=value)


def resolve_subject_local_moment(subject: Any) -> tuple[int, int, int, float]:
    """Local (wall-clock) birth/anchor components of a subject-like model.

    Returns ``(year, month, day, hour_float)`` without ever building a
    ``datetime``, so BCE subjects work. Split-component subjects are read
    directly; ISO-only subjects (returns, Davison) are parsed at face value,
    negative years included. Seconds are retained in the hour fraction: the
    subject model carries no split seconds field, so when the subject lacks
    a ``seconds`` attribute they are recovered from the local ISO timestamp
    (which preserves them). A midpoint composite carries neither and is
    rejected: it has no single moment for a time-lord timeline to anchor to.

    Raises:
        KerykeionException: When the subject has no usable moment.
    """
    return _native.calendar_subject_local(subject=subject)


# Perspectives whose planet longitudes share the Earth frame of the angles
# and houses. Techniques built on house cusps, angles, house placements or
# sign rulership read the chart as seen from Earth; a chart measured from
# another origin (Heliocentric, Barycentric, Selenocentric, planetocentric)
# would feed them plausible-looking but frame-inconsistent data.
TERRESTRIAL_PERSPECTIVES = frozenset({"Apparent Geocentric", "True Geocentric", "Topocentric"})


def has_terrestrial_frame(subject: Any) -> bool:
    """Whether the subject's planet longitudes share the angles' Earth frame.

    A subject that carries no ``perspective_type`` at all is trusted:
    duck-typed inputs default to the geocentric contract.
    """
    return _native.utility_has_terrestrial_frame(
        subject=subject,
        terrestrial=TERRESTRIAL_PERSPECTIVES,
    )


def require_same_frame(first: Any, second: Any) -> None:
    """
    Reject two subjects whose astrological reference frame differs.

    Aspects, synastry, transits, relationship scores and house overlays between
    two charts are only meaningful when both charts are cast in the same
    reference frame. Mixing e.g. a Tropical chart with a Sidereal (Lahiri) one
    compares longitudes measured from different zero points and silently yields
    aspects/scores that look plausible but are astronomically meaningless (a
    tropical×sidereal pair reports dozens of spurious aspects for the same sky).

    Mirrors the frame checks ``CompositeSubjectFactory`` already performs:
    ``zodiac_type``, ``perspective_type`` and — only for Sidereal charts —
    ``sidereal_mode`` (plus the custom ayanamsa epoch/offset when
    ``sidereal_mode`` is ``'USER'``). The house-system identifier is NOT checked
    here: it is irrelevant to inter-chart aspects and house overlays legitimately
    compare two subjects using different house systems.

    Inputs that do not expose ``zodiac_type`` at all (e.g. ``None``) are
    rejected up front: hand-built ``CompositeSubjectModel`` /
    ``PlanetReturnModel`` inputs are fine (the frame fields live on the shared
    base model), but a non-subject input must fail here with a clear message
    rather than crash later with a raw ``AttributeError`` in a consumer.

    Args:
        first: The first subject (any model exposing the frame attributes).
        second: The second subject.

    Raises:
        KerykeionException: If either input is not a subject-like model
            (missing the frame attributes), or if the two subjects do not
            share the same frame.
    """
    return _native.aspect_same_frame(first=first, second=second)


def normalize_longitude(longitude: float) -> float:
    """Normalize a longitude to the [-180, 180) range the ephemeris backend expects.

    A caller passing an un-normalized longitude (e.g. 370° == 10° E, or -190°
    == 170° E) would otherwise leak a raw backend CoordinateError from the
    houses call. Wrap it into range instead, matching the astronomical meaning.

    A longitude already in range is returned UNCHANGED (no modulo round-off), so
    ordinary inputs keep their exact value.
    """
    return _native.utility_normalize_longitude(longitude=longitude)


def safe_timezone(tz_str: str) -> ZoneInfo:
    """Resolve an IANA timezone string, raising ``KerykeionException`` if invalid.

    Backed by :class:`zoneinfo.ZoneInfo`, which reads the platform TZif files in
    full and extrapolates beyond the last recorded transition from the zone's
    POSIX TZ rule. That matters for an ephemeris library: a transition table
    truncated to the 32-bit time_t range freezes the offset outside roughly
    1902-2037, so every chart cast for a future year keeps or loses DST at the
    wrong instant (in Rome, a year-5000 chart lands ~11.8° off on the
    Ascendant), and pre-1902 wall times silently reuse the 1902 offset instead
    of the zone's Local Mean Time record.

    Building a ``ZoneInfo`` can fail in four distinct ways where a single
    ``KeyError`` subclass used to cover everything: ``ZoneInfoNotFoundError``
    (unknown key), ``ValueError`` (empty string, absolute path, or a ``..``
    component in the key), ``TypeError`` (a non-string, e.g. ``None``) and
    ``OSError`` (the tz database entry exists but cannot be read). Neither of
    the last two is hypothetical: ``AstrologicalSubjectModel.tz_str`` is
    ``Optional[str]`` because composite charts have no single zone, and GeoNames
    can answer with an empty ``timezoneId`` (see ``fetch_geonames``). All four
    are wrapped here so every public entry point (from_iso_utc_time,
    from_current_time, EphemerisDataFactory, RelocatedChartFactory.relocate, and
    the timing factories via ``sun_times.resolve_timezone``) fails uniformly with
    the library's own exception. This is the ONE place that decides that set —
    ``resolve_timezone`` delegates here rather than keeping a second list that
    would drift.
    """
    return _native.timezone_safe(key=tz_str)








def is_nonexistent(naive: datetime, tz: _tzinfo) -> bool:
    """Whether a naive wall time never occurred in ``tz`` (spring-forward gap).

    Detected by round-tripping through UTC: a wall time inside a gap has no UTC
    instant that maps back to it, so the round trip lands on a *different* wall
    time. An existing time round-trips exactly, ambiguous ones included.

    Must be tested BEFORE :func:`is_ambiguous`: a gap also reports two different
    fold offsets, so an ambiguity-first diagnosis would mislabel every gap.
    """
    return _native.timezone_is_nonexistent(wall=naive, zone=tz)


def is_ambiguous(naive: datetime, tz: _tzinfo) -> bool:
    """Whether a naive wall time occurred twice in ``tz`` (fall-back fold).

    True only for a wall time that really repeats; a spring-forward gap, which
    also yields two different fold offsets, is excluded via
    :func:`is_nonexistent`.
    """
    return _native.timezone_is_ambiguous(wall=naive, zone=tz)


# Below this instant a non-unique wall time is resolved, never rejected.
#
# Two independent facts put the line exactly here.
#
# Daylight saving did not exist yet. The earliest SEASONAL transition anywhere in
# the tz database — a shift that returns to the previous offset within a year —
# is from 1916. What sits below the horizon instead are the 19th-century
# adoptions of mean and standard time: one-off, permanent moves of a zone's
# clock. The database records them in the same shape as a seasonal shift, so they
# arrive here indistinguishable, and "was daylight saving in effect?" is not a
# question 1893 can answer. Asking a caller to answer it about their own birth
# certificate is asking for a guess.
#
# And it is where the previous backend's horizon already was. That transition
# table began at 1901-12-13 20:45:52 — the 32-bit ``time_t`` floor — with no
# recorded transition below it, so an earlier wall time fell through to the zone's
# opening mean-time record and was ALWAYS resolvable: measured at the midpoint of
# all 299 pre-1902 gap and fold windows, the old backend rejected none of them.
# Putting the horizon just above the floor restores that, and only that. The
# offsets themselves do NOT come back: where the truncated table had swallowed a
# real transition it also froze the answer, so e.g. Australia/Adelaide on
# 1899-05-01 read +09:14 there and reads its adopted +09:00 here — 14 minutes
# better, deliberately not restored.
#
# The 18 days between the floor and the constant are empty (zero transitions), so
# the two are behaviourally identical and the rounder date is the readable one.
# Not 1900, though: 43 transitions fall in ``[1900, 1902)`` — Asia/Shanghai's on
# 1900-12-31, the whole Alaska group on 1900-08-20 — and those resolved under the
# old backend too.


def localize_naive(naive: datetime, tz: _tzinfo, *, is_dst: Optional[bool] = None) -> datetime:
    """Attach ``tz`` to a naive wall time, resolving DST transitions explicitly.

    ``is_dst`` disambiguates a wall time that a transition makes non-unique:

    * ``True``  → the reading with the LARGER UTC offset (clocks moved forward)
    * ``False`` → the reading with the SMALLER UTC offset
    * ``None``  → raise, rather than guess — but only above
      :data:`_PRE_DAYLIGHT_SAVING_HORIZON`, below which the question does not
      arise and the wall time resolves to the offset in force before the change.

    The clock decides, never the zone's ``dst()`` flag and never a fixed ``fold``
    index. Not the fold, because the correspondence between the two INVERTS
    between a fall-back and a gap: inside a fold ``fold=0`` is the summer
    reading, inside a spring-forward gap it is the winter one, so a hardcoded
    value would be right on one side of the year and wrong on the other.

    That warning does not touch the pre-1902 branch, which also hardcodes
    ``fold=0``: what inverts is the mapping from ``is_dst``, not the meaning of
    the index. PEP 495 defines ``fold=0`` as the EARLIER of the two readings in
    a fold and as the pre-transition offset in a gap — "what the clock showed
    before the change" — in both directions of the year alike.

    Not ``dst()``, because that flag is not portable. Different builds of the tz
    database record the same zone differently — for Ireland one encodes summer
    as ``dst()=+1h`` against a winter of ``0``, another encodes summer as ``0``
    against a winter of ``-1h``. Keying on the flag would hand the caller a
    different hour depending on which database the host ships, and this library
    is meant to give one answer for one birth. The offsets carry the same
    information without the encoding: measured across 23 zones and every
    transition from 1902 to 2037, on both encodings, the side with a positive
    ``dst()`` is always the side with the larger offset.

    One consequence is worth stating. A wall time can also repeat because the
    STANDARD offset changed rather than because summer time ended — a zone moved
    between administrations, say. Modern tz data flags neither reading as
    daylight saving there, so no "is DST in effect" answer exists to give; the
    rule still returns something deterministic, but the question does not really
    apply to that instant.

    An explicit ``is_dst`` never raises — the caller has already answered the
    only question a gap or a fold can ask.

    Args:
        naive: A wall time with ``tzinfo`` unset.
        tz: The zone to interpret it in.
        is_dst: Disambiguator; ``None`` means "reject anything non-unique".

    Raises:
        KerykeionException: If ``is_dst`` is None, the wall time is at or above
            :data:`_PRE_DAYLIGHT_SAVING_HORIZON`, and it either does not exist
            or occurs twice in ``tz``.
    """
    return _native.timezone_localize(wall=naive, zone=tz, is_dst=is_dst)


def localize_naive_with_longitude_lmt(
    naive: datetime,
    tz: _tzinfo,
    *,
    longitude: float,
    is_dst: Optional[bool] = None,
) -> datetime:
    """Localize a wall time, replacing only a synthetic IANA ``LMT`` record.

    An IANA zone's opening ``LMT`` offset belongs to the zone's reference city,
    not necessarily to the observer's longitude. When that placeholder is all
    the database has, use local mean time at the actual longitude instead
    (15 degrees per hour, rounded to the whole second). Named historical records
    such as RMT, BMT or KMT remain untouched because they describe civil clocks
    that were genuinely observed.
    """
    return _native.timezone_localize_lmt(
        wall=naive,
        zone=tz,
        longitude=longitude,
        is_dst=is_dst,
    )


def utc_to_local_with_longitude_lmt(instant: datetime, tz: _tzinfo, *, longitude: float) -> datetime:
    """Render an aware instant locally with the same synthetic-LMT policy.

    The input instant is unambiguous. Convert it through the IANA zone first;
    only if that lands on its synthetic opening ``LMT`` record, re-render the
    same instant through local mean time at the observer's longitude.
    """
    return _native.timezone_utc_lmt(instant=instant, zone=tz, longitude=longitude)


# =============================================================================
# ANGULAR MATHEMATICS
# =============================================================================


def wrap_180(angle: Union[int, float]) -> float:
    """Wrap an angle in degrees into the signed range ``[-180, 180)``.

    Useful both for signed angular differences (``wrap_180(a - b)``) and for
    normalizing geographic longitudes; exactly 180° maps to -180° (the same
    meridian/separation).
    """
    return _native.utility_wrap_180(angle=angle)


def circular_mean(first_position: Union[int, float], second_position: Union[int, float]) -> float:
    """
    Calculate the circular mean of two angular positions.

    This method correctly handles positions that cross the 0°/360° boundary,
    avoiding errors that occur with simple arithmetic means.

    Exactly antipodal positions (180° apart) have no unique circular mean;
    they are resolved deterministically as the plain average of the
    normalized positions, ``((a + b) / 2) % 360``. This is the shorter-arc
    midpoint convention of the midpoint literature (Ebertin, Witte), and
    ``MidpointFactory._shorter_arc_midpoint`` delegates here.

    Args:
        first_position: First angular position in degrees (0-360)
        second_position: Second angular position in degrees (0-360)

    Returns:
        The circular mean position in degrees, always in the range [0, 360)
    """
    return _native.utility_circular_mean(first=first_position, second=second_position)


def circular_sort(degrees: list[Union[int, float]]) -> list[Union[int, float]]:
    """
    Sort degrees in circular clockwise progression starting from the first element.

    Args:
        degrees: List of numeric degree values

    Returns:
        List sorted by clockwise distance from the first element

    Raises:
        ValueError: If the list is empty or contains non-numeric values
    """
    return _native.utility_circular_sort(degrees=degrees)


# =============================================================================
# DATE/TIME UTILITIES
# =============================================================================


def format_iso_display(iso_datetime_string: str, fmt: str = "%Y-%m-%d %H:%M") -> str:
    """Format an ISO datetime string for display, supporting BCE dates.

    For modern dates (year >= 1), delegates to ``datetime.fromisoformat`` +
    ``strftime``.  For BCE dates (leading ``-``), parses the components
    manually and applies a subset of strftime-style directives.

    Supported format codes: ``%Y``, ``%m``, ``%d``, ``%H``, ``%M``, ``%S``.

    Args:
        iso_datetime_string: ISO 8601 string, possibly with a negative year.
        fmt: strftime-compatible format string.

    Returns:
        Formatted date/time string.
    """
    # BCE ("-YYYY-...") and ISO year 0 ("0000-...", i.e. 1 BCE) both fall outside
    # datetime.fromisoformat's range (its minimum year is 1); parse them manually.
    return _native.calendar_display(value=iso_datetime_string, format=fmt)


def extract_year_from_iso(iso_datetime_string: str) -> int:
    """Extract the year as an integer from an ISO datetime string, including BCE dates.

    Args:
        iso_datetime_string: ISO 8601 string, possibly with a negative year.

    Returns:
        Year as integer (e.g. -500, 0, 1940).
    """
    return _native.calendar_year(value=iso_datetime_string)


def format_absolute_degrees(value: float, decimals: int = 2) -> str:
    """Format a longitude so the number never contradicts the sign beside it.

    ``format_degrees_below_bound(value, 360.0)`` only guards the wrap at the end
    of the circle. The boundary that matters for a longitude printed next to a
    sign label is its own sign's ceiling: 149.99687 rounds to ``"150.00"``, which
    is zero degrees of Virgo, on a row that says Leo.
    """
    return _native.utility_format_absolute_degrees(value=value, decimals=decimals)


def format_degrees_below_bound(value: float, upper_bound: float, decimals: int = 2) -> str:
    """Format a degree value, guaranteeing the rounded string stays *below* ``upper_bound``.

    A within-sign ``position`` lives in ``[0, 30)`` and an ``abs_pos`` in ``[0, 360)``,
    but a point can sit within ~0.005° of the upper cusp. Naive ``f"{v:.2f}"`` rounds
    such a value UP across the boundary, printing an impossible ``"30.00"`` (that is 0°
    of the *next* sign) or an out-of-range ``"360.00"`` while the ``sign`` label still
    shows the current sign. Clamp the rounded value to the largest representable value
    strictly below the cusp so the number stays consistent with the sign — the chart
    drawing path floors for exactly this reason (see ``convert_decimal_to_degree_string``).

    Args:
        value: The degree value to format (assumed already normalized to ``[0, upper_bound)``).
        upper_bound: Exclusive upper cusp (``30.0`` for a within-sign position, ``360.0`` for abs_pos).
        decimals: Number of fractional digits (default 2).

    Returns:
        The formatted string, never equal to or above ``upper_bound``.
    """
    return _native.utility_format_degrees_below_bound(
        value=value,
        upper_bound=upper_bound,
        decimals=decimals,
    )


def format_timedelta_hhmm(td: timedelta) -> str:
    """Render a duration as ``H:MM`` (rounded to whole minutes).

    Shared by the report and LLM-context serializers so both surfaces display a
    duration (e.g. the Sun's day length) in the same ``H:MM`` form rather than
    diverging into ``str(timedelta)`` (``H:MM:SS``).
    """
    # Half-up rounding to whole minutes (callers always pass non-negative
    # durations); avoids round()'s ties-to-even, which would render e.g. 0:30 as
    # 0:00 and 2:30 as 0:02.
    return _native.calendar_duration(value=td)



def format_ancient_iso(year: int, month: int, day: int, decimal_hour: float, utc_offset_hours: float) -> str:
    """Format a date with potentially negative year as an ISO 8601 extended-year string.

    Produces strings like ``"-0500-03-21T12:00:00+01:35"`` for dates that
    Python's ``datetime`` cannot represent (year < 1).

    Args:
        year: Calendar year in astronomical numbering (0 = 1 BCE, −1 = 2 BCE, etc.).
        month: Month (1–12).
        day: Day of month (1–31).
        decimal_hour: Hour as a decimal (e.g. 14.5 = 14:30:00).
        utc_offset_hours: UTC offset in decimal hours (east-positive).

    Returns:
        ISO 8601 formatted string with extended year.
    """
    # Round to the nearest second (with midnight day-carry) via the shared helper
    # so this and the BCE branch of RelocatedChartFactory decompose identically.
    return _native.calendar_ancient(
        year=year,
        month=month,
        day=day,
        hour=decimal_hour,
        offset=utc_offset_hours,
    )


def datetime_to_julian(dt: datetime) -> float:
    """
    Convert a Python datetime object to Julian Day Number.

    The datetime is interpreted in the proleptic Gregorian calendar (the
    calendar Python's ``datetime`` uses), matching ``julian_to_datetime``
    so the two functions round-trip for all representable dates.

    Timezone-aware datetimes are converted to UTC first; naive datetimes
    are assumed to already be in UT.

    Args:
        dt: The datetime object to convert

    Returns:
        The corresponding Julian Day Number (JD) as a float
    """
    return _native.calendar_datetime_jd(value=dt)


def julian_to_datetime(jd: float) -> datetime:
    """
    Convert a Julian Day Number to a Python datetime object.

    The result is expressed in the proleptic Gregorian calendar — the
    calendar Python's ``datetime`` natively uses — for ALL dates, including
    those before the 1582 Gregorian reform. This makes the function the
    exact inverse of ``datetime_to_julian``; the historical Julian-calendar
    branch used previously broke the round trip by ~10 days for
    pre-1582 dates.

    Args:
        jd: Julian Day Number as a float

    Returns:
        The corresponding datetime object (proleptic Gregorian, UT)

    Raises:
        ValueError: For JDs before year 1 CE (datetime cannot represent
            BCE dates; use the ephemeris backend's ``revjul`` for those).
    """
    return _native.calendar_jd_python_datetime(jd=jd)


# =============================================================================
# SVG PROCESSING UTILITIES
# =============================================================================


def inline_css_variables_in_svg(svg_content: str) -> str:
    """
    Replace CSS custom properties (variables) with their values in SVG content.

    Extracts CSS variables from style blocks, replaces var() references with actual values,
    and removes all style blocks from the SVG.

    Args:
        svg_content: The original SVG string with CSS variables

    Returns:
        Modified SVG with CSS variables inlined and style blocks removed
    """
    return _native.utility_inline_css_variables_in_svg(value=svg_content)


# =============================================================================
# STATISTICAL UTILITIES
# =============================================================================


def distribute_percentages_to_100(values: dict[str, float]) -> dict[str, int]:
    """
    Distribute percentages so they sum to exactly 100.

    This function uses a largest remainder method to ensure that
    the percentage total equals 100 even after rounding.

    Args:
        values: Dictionary with keys and their raw percentage values

    Returns:
        Dictionary with the same keys and integer percentages that sum to 100
    """
    return _native.utility_distribute_percentages_to_100(values=values)


def calculate_moon_phase(moon_abs_pos: float, sun_abs_pos: float) -> LunarPhaseModel:
    """
    Calculate lunar phase information from Sun and Moon positions.

    The lunation day (1-28) is the bin index and keeps its historical meaning.
    The name, the emoji, the major phase and the stage all come from the
    separation itself, through the windows centred on the events — the bin index
    is NOT their source, because its boundaries do not sit where the events do.

    Args:
        moon_abs_pos: Absolute position of the Moon in degrees
        sun_abs_pos: Absolute position of the Sun in degrees

    Returns:
        LunarPhaseModel containing phase data, emoji, and name
    """
    return _native.utility_calculate_moon_phase(moon=moon_abs_pos, sun=sun_abs_pos)

# Binding-only namespace references for the two shared aspect-frame helpers.
