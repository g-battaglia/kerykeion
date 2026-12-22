"""
Composite Subject Factory Module

This module provides functionality for creating composite astrological charts from two
individual astrological subjects. A composite chart represents the relationship between
two people by calculating midpoint positions between corresponding planetary placements
and house cusps.

The module implements the midpoint composite technique, which is the most commonly used
method for relationship astrology. This technique creates a single chart that symbolizes
the energy and dynamics of the relationship itself, rather than comparing individual charts.

Key Features:
- Midpoint calculation for all planetary positions
- Midpoint calculation for house cusp positions
- Proper handling of zodiacal boundary crossings (0°/360°)
- Validation of compatible astrological settings between subjects
- Lunar phase calculation for composite charts
- Support for all standard astrological points and house systems

Classes:
    CompositeSubjectFactory: Main factory class for creating composite charts

Dependencies:
    - AstrologicalSubjectFactory: For working with individual astrological subjects
    - Various schemas modules: For type definitions and models
    - utilities module: For astrological calculations and helper functions

Example Usage:
    >>> from kerykeion import AstrologicalSubjectFactory, CompositeSubjectFactory
    >>> person1 = AstrologicalSubjectFactory.from_birth_data(...)
    >>> person2 = AstrologicalSubjectFactory.from_birth_data(...)
    >>> composite = CompositeSubjectFactory(person1, person2)
    >>> composite_chart = composite.get_midpoint_composite_subject_model()

Author: Giacomo Battaglia
Copyright: (C) 2025 Kerykeion Project
License: AGPL-3.0
"""

# Source declarations/imports are consumed by current native namespaces.
# ruff: noqa: F401,I001,E501
from kerykeion import _native

import logging

from typing import Optional, Sequence, Union, get_args

# Fix the circular import by changing this import
from kerykeion.astrological_subject.factory import (
    AstrologicalSubjectFactory,
    OPPOSITE_PAIRS,
)
from kerykeion.predictive.utils import jd_to_ymd_hms
from kerykeion.schemas.exceptions import KerykeionException
from kerykeion.schemas.models import CompositeSubjectModel, AstrologicalSubjectModel, PolarHouseFallbackModel
from kerykeion.schemas.literals import (
    CompositeHouseFrame,
    CompositeHouseAnchor,
    ZodiacType,
    PerspectiveType,
    HousesSystemIdentifier,
    SiderealMode,
    AstrologicalPoint,
    Houses,
    CompositeChartType,
)
from kerykeion.utilities.core import (
    ANGLE_CUSP_INDEX,
    angle_is_its_cusp,
    coincident_cusp_groups,
    cusps_are_a_house_division,
    house_spans,
    get_kerykeion_point_from_degree,
    get_planet_house,
    circular_mean,
    calculate_moon_phase,
    find_common_active_points,
)
















def composite_frame(
    first_cusps: Sequence[float],
    second_cusps: Sequence[float],
    first_angles: tuple[float, float],
    second_angles: tuple[float, float],
    anchor: CompositeHouseAnchor = "auto",
) -> tuple[tuple[float, float, float, float], list[float], bool]:
    """The twelve composite cusps, and the frame everything else hangs from.

    Each composite cusp is the midpoint of the two charts' cusps of the SAME
    number, and keeps that number: the tenth cusp is the midpoint of the tenths,
    which is the composite Midheaven under any quadrant system. Re-sorting by
    longitude instead would file it into a lower slot and swap the Midheaven with
    the Imum Coeli.

    Between two points on a circle there are two midpoints, half a turn apart.
    Taking the nearer one is right, and taking it for each of the twelve
    *independently* is what breaks: when the two charts' angles are nearly
    opposed the separations straddle 180 degrees, the choice flips partway round
    the ring, and the twelve arcs come to 1080 degrees instead of 360. That is
    not a house division at all — measured here, about one couple in eighteen at
    ordinary latitudes.

    The profession's answer, and this one: hold one **angle** at its near midpoint
    and let everything else follow from it. Solar Fire calls the result adjusting
    cusps "to be long-arc midpoints instead of short-arc"; Kepler and Sirius call
    it "flipping the houses 180 degrees if necessary", and name their two methods
    after the angle each never flips. Which angle is held is the ``anchor``.

    It has to be the angle and not the cusp of the same number. Under a quadrant
    system they are one point and the distinction is idle, but under whole sign,
    equal, Morinus or meridian houses the first cusp is not the Ascendant — and
    anchoring on the cusp then makes the composite Ascendant itself depend on the
    house system, by exactly half a turn. Anchored on the angle, both angles come
    out house-system-independent (their arcs from each other are), while the
    identity with the cusp survives wherever the parents had it, because a cusp
    that IS its angle sits zero degrees from the origin in both charts.

    Every position is placed by measuring its arc from a held origin in each
    chart and averaging the two. Halving an arc taken modulo 360 lands on the
    near midpoint or the far one according to how many times the pair wrapped,
    and it is that count which carries one choice to everything on the wheel: so
    every position is still a midpoint of its own pair — the rule as Townley
    states it — while the twelve cusps cover the circle exactly once.

    A ring whose near midpoints already run in order needs no repair and keeps
    them — that is most of them. Not value for value, though, and in two sizes: a
    cusp the parents put exactly opposite another is snapped back onto it first,
    which moves it by up to about a thousandth of a degree on a near-antipodal
    pair; and where an angle that IS a cusp disagrees with the frame, the whole
    ring turns half a circle to meet it, in-order or not. That second one is most
    of the times it fires — 13 of 13 on one mixed-latitude sweep, 30 of 36 on a
    polar one — and it moves all twelve cusps, not one. The frame is still built
    and returned for these, because the angles hang from it and must not depend on
    whether the cusps happened to need repairing.

    Args:
        first_cusps: The first subject's twelve cusps, in house order.
        second_cusps: The second subject's twelve cusps, in house order.
        first_angles: The first subject's (Ascendant, Midheaven).
        second_angles: The second subject's (Ascendant, Midheaven).
        anchor: Which angle is held. See
            :data:`~kerykeion.schemas.literals.CompositeHouseAnchor`.

    Returns:
        The frame — ``(first_origin, second_origin, origin_midpoint, step)`` —
        the twelve cusps, and whether the frame is coherent: ``False`` when no
        one frame spans the two charts' houses, in which case a position placed
        on it does not belong to the ring returned beside it. Two charts running
        opposite ways do that, and so does a single parent inside the polar
        circle whose own cusps are not ordered at all.
    """
    return _native.composite_frame_typed(
        first=first_cusps,
        second=second_cusps,
        first_angles=first_angles,
        second_angles=second_angles,
        anchor=anchor,
    )



def place_on_composite_frame(
    first_value: float, second_value: float, frame: tuple[float, float, float, float]
) -> float:
    """One position, placed on the frame :func:`composite_frame` returned.

    The arc from the held origin to the position, measured in each chart and
    averaged. Halving an arc taken modulo 360 lands on the near midpoint or the
    far one according to how many times the pair wrapped, and it is that count
    which carries one choice to everything on the wheel: the result is always a
    midpoint of the two positions, and the frame decides which of the two.
    """
    return _native.composite_place_typed(first=first_value, second=second_value, frame=frame)



def composite_house_cusps(
    first_cusps: Sequence[float],
    second_cusps: Sequence[float],
    anchor: CompositeHouseAnchor = "auto",
    first_angles: Optional[tuple[float, float]] = None,
    second_angles: Optional[tuple[float, float]] = None,
) -> list[float]:
    """The twelve composite cusps. See :func:`composite_frame` for the reasoning.

    With the angles omitted the first and tenth cusps stand in for them, which is
    exact under any quadrant system and the best available when a caller has
    cusps and nothing else.
    """
    return _native.composite_cusps_typed(
        first=first_cusps,
        second=second_cusps,
        anchor=anchor,
        first_angles=first_angles,
        second_angles=second_angles,
    )






class CompositeSubjectFactory:
    """
    Factory class to create composite astrological charts from two astrological subjects.

    A composite chart represents the relationship between two people by calculating the midpoint
    between corresponding planetary positions and house cusps. This creates a single chart
    that symbolizes the energy of the relationship itself.

    Currently supports the midpoint method for composite chart calculation, where:
    - Planetary positions are calculated as the circular mean of corresponding planets
    - House cusps are calculated as the circular mean of corresponding houses
    - Each composite cusp keeps its own house number; cusps are deliberately NOT
      re-sorted by longitude (that would swap the composite MC and IC — see
      _calculate_midpoint_composite_points_and_houses)
    - Only common active points between both subjects are included

    The resulting composite chart maintains the zodiac type, sidereal mode, houses system,
    and perspective type of the input subjects (which must be identical between subjects).

    Attributes:
        model (CompositeSubjectModel | None): The generated composite subject model
        first_subject (AstrologicalSubjectModel): First astrological subject
        second_subject (AstrologicalSubjectModel): Second astrological subject
        name (str): Name of the composite chart
        composite_chart_type (CompositeChartType): Type of composite chart (currently "Midpoint")
        zodiac_type (ZodiacType): Zodiac system used (Tropical or Sidereal)
        sidereal_mode (SiderealMode | None): Sidereal calculation mode if applicable
        houses_system_identifier (HousesSystemIdentifier): House system identifier
        houses_system_name (str): Human-readable house system name
        perspective_type (PerspectiveType): Astrological perspective type
        houses_names_list (list[Houses]): List of house names
        active_points (list[AstrologicalPoint]): Common active planetary points

    Example:
        >>> first_person = AstrologicalSubjectFactory.from_birth_data(
        ...     "John", 1990, 1, 1, 12, 0, "New York", "US"
        ... )
        >>> second_person = AstrologicalSubjectFactory.from_birth_data(
        ...     "Jane", 1992, 6, 15, 14, 30, "Los Angeles", "US"
        ... )
        >>> composite = CompositeSubjectFactory(first_person, second_person)
        >>> composite_model = composite.get_midpoint_composite_subject_model()

    Raises:
        KerykeionException: When subjects have incompatible settings (different zodiac types,
                           sidereal modes, house systems, or perspective types)
    """

    model: Union[CompositeSubjectModel, None]
    first_subject: AstrologicalSubjectModel
    second_subject: AstrologicalSubjectModel
    name: str
    composite_chart_type: CompositeChartType
    zodiac_type: ZodiacType
    sidereal_mode: Union[SiderealMode, None]
    houses_system_identifier: HousesSystemIdentifier
    houses_system_name: str
    perspective_type: PerspectiveType
    houses_names_list: list[Houses]
    active_points: list[AstrologicalPoint]

    def __init__(
        self,
        first_subject: AstrologicalSubjectModel,
        second_subject: AstrologicalSubjectModel,
        chart_name: Union[str, None] = None,
        house_anchor: CompositeHouseAnchor = "auto",
    ):
        """
        Initialize the composite subject factory with two astrological subjects.

        Validates that both subjects have compatible settings and extracts common
        active points for composite chart calculation.

        Args:
            first_subject (AstrologicalSubjectModel): First astrological subject for the composite
            second_subject (AstrologicalSubjectModel): Second astrological subject for the composite
            chart_name (str | None, optional): Custom name for the composite chart.
                                             If None, generates name from subject names.
                                             Defaults to None.
            house_anchor (CompositeHouseAnchor, optional): Which angle keeps its near
                                             midpoint. It decides the frame every
                                             chart is placed on, not only the ones
                                             whose ring needs repairing: of 431
                                             composites needing no repair, 14 had an
                                             angle moved by it, every one of them by
                                             exactly half a circle. Defaults to "auto".

        Raises:
            KerykeionException: If either input is not an astrological subject model
                              (e.g. None), or if subjects have different zodiac types,
                              sidereal modes, house systems, house system names, or
                              perspective types.

        Note:
            Both subjects must have identical astrological calculation settings to ensure
            meaningful composite chart calculations.
        """
        update = _native.composite_init_typed(
            first=first_subject,
            second=second_subject,
            name=chart_name,
            house_anchor=house_anchor,
        )
        self.__dict__.update(update.fields)
        return update.finish()

    def _composite_inputs(self):
        return {
            "first": self.first_subject,
            "second": self.second_subject,
            "name": self.name,
            "active_points": self.active_points,
            "chart_type": self.composite_chart_type,
            "house_anchor": self.house_anchor,
            "configuration": {
                "zodiac_type": self.zodiac_type,
                "sidereal_mode": self.sidereal_mode,
                "custom_ayanamsa_t0": self.custom_ayanamsa_t0,
                "custom_ayanamsa_ayan_t0": self.custom_ayanamsa_ayan_t0,
                "houses_system_identifier": self.houses_system_identifier,
                "houses_system_name": self.houses_system_name,
                "perspective_type": self.perspective_type,
                "houses_names_list": self.houses_names_list,
            },
        }


    def __str__(self):
        """
        Return string representation of the composite subject.

        Returns:
            str: Human-readable string describing the composite chart.
        """
        return f"Composite Chart Data for {self.name}"

    def __repr__(self):
        """Return the same chart-name description as str(self), without calculating a chart."""
        return f"Composite Chart Data for {self.name}"

    def __eq__(self, other):
        """
        Check equality with another composite subject.

        Args:
            other (CompositeSubjectFactory): Another composite subject to compare with.

        Returns:
            bool: True if both subjects and chart name are identical.
        """
        if not isinstance(other, CompositeSubjectFactory):
            return NotImplemented
        return _native.composite_eq_typed(
            left=(self.first_subject, self.second_subject, self.name, self.house_anchor),
            right=(other.first_subject, other.second_subject, other.name, other.house_anchor),
        )

    def __hash__(self):
        """
        Generate hash for the composite subject.

        Hashes stable scalar identifiers instead of the subject models
        themselves: AstrologicalSubjectModel is a non-frozen Pydantic model,
        so hashing it raises TypeError. Consistent with __eq__ — equal
        factories have equal subjects (hence equal names/julian days) and
        equal chart names.

        Returns:
            int: Hash value based on both subjects' identity scalars and chart name.
        """
        return hash((
            self.first_subject.name,
            self.first_subject.julian_day,
            self.second_subject.name,
            self.second_subject.julian_day,
            self.name,
            self.house_anchor,
        ))

    def __copy__(self):
        """
        Create a shallow copy of the composite subject.

        The anchor travels with it. Rebuilding without it silently reverts to
        ``"auto"``, and on a pair whose angles are opposed that turns the copy's
        cusp ring half a circle away from the original's.

        Returns:
            CompositeSubjectFactory: New instance with the same subjects, name
            and house anchor.
        """
        return CompositeSubjectFactory(self.first_subject, self.second_subject, self.name, house_anchor=self.house_anchor)

    def __setitem__(self, key, value):
        """
        Set an attribute using dictionary-style access.

        Args:
            key (str): Attribute name to set.
            value: Value to assign to the attribute.
        """
        setattr(self, key, value)

    def __getitem__(self, key):
        """
        Get an attribute using dictionary-style access.

        Args:
            key (str): Attribute name to retrieve.

        Returns:
            Any: Value of the requested attribute.

        Raises:
            AttributeError: If the attribute doesn't exist.
        """
        return getattr(self, key)





    def get_midpoint_composite_subject_model(self):
        """
        Generate the complete composite chart model using the midpoint technique.

        This is the main public method for creating a composite chart. It orchestrates
        the calculation of all composite positions and creates a complete CompositeSubjectModel
        containing all necessary astrological data for the relationship chart.

        The process includes:
        1. Calculating midpoint positions for all planets and house cusps
        2. Computing the composite lunar phase
        3. Assembling all data into a comprehensive model

        Returns:
            CompositeSubjectModel: Complete composite chart data model containing:
                - All calculated planetary positions and their house placements
                - House cusp positions maintaining proper house system order
                - Lunar phase information for the composite chart
                - All metadata from the original subjects (names, chart type, etc.)

        Example:
            >>> composite = CompositeSubjectFactory(person1, person2, "Our Relationship")
            >>> model = composite.get_midpoint_composite_subject_model()
            >>> print(f"Composite Sun at {model.sun.abs_pos}° in House {model.sun.house}")

        Note:
            This method performs all calculations internally and returns a complete,
            ready-to-use composite chart model suitable for analysis or chart drawing.
        """
        calculation = _native.composite_midpoint_typed(inputs=self._composite_inputs())
        self.__dict__.update(calculation.fields)
        return calculation.finish()

    def get_davison_composite_subject_model(
        self,
        *,
        custom_ayanamsa_t0: Union[float, None] = None,
        custom_ayanamsa_ayan_t0: Union[float, None] = None,
    ) -> CompositeSubjectModel:
        """Generate a Davison composite chart.

        A Davison chart calculates the midpoint in **time** and **space**
        between two birth moments, then casts a standard natal chart for
        that derived moment and location.

        Unlike the midpoint composite (which averages planetary positions),
        the Davison chart is a real chart with valid astronomical positions
        that actually occurred at the computed date and location.

        Args:
            custom_ayanamsa_t0: Reference epoch (Julian Day) for the custom
                ayanamsa. Required when the subjects use ``sidereal_mode="USER"``.
            custom_ayanamsa_ayan_t0: Ayanamsa value (degrees) at ``t0``.
                Required when the subjects use ``sidereal_mode="USER"``.

        Returns:
            CompositeSubjectModel with composite_chart_type="Davison".
        """
        return _native.composite_davison_typed(
            inputs=self._composite_inputs(),
            custom_t0=custom_ayanamsa_t0,
            custom_ayan=custom_ayanamsa_ayan_t0,
        )
