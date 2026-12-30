"""Installed public root-namespace checks, not full Python 1:1 acceptance.

Proves the top-level ``kerykeion`` namespace exposes the pinned 6.0.3 root
surface (124 names in pinned order): every factory, chart/report entry
point, canonical model, settings/context helper, shared predictive
constant and backend label resolves to the same object served by its
canonical subpackage, the four removed-v5 names raise the pinned
migration ``ImportError`` (PEP 562), unknown names still raise
``AttributeError``, and ``__version__`` is present. Before this slice the
root exported only 38 factory names, so ``from kerykeion import
ChartDrawer`` (and the other 86 names) failed. No Python astronomy engine
is imported; computation still rides the private ``_native`` kernel, which
is not default LibEphemeris parity.
"""

import importlib.abc
import sys
import unittest

PIN_ALL = [
    "AstrologicalSubjectFactory", "CompositeSubjectFactory",
    "PlanetaryReturnFactory", "ChartDataFactory", "EphemerisDataFactory",
    "TransitsTimeRangeFactory", "MoonPhaseDetailsFactory", "SunTimesFactory",
    "PlanetaryHoursFactory", "VoidOfCourseMoonFactory",
    "PlanetaryPhenomenaFactory", "EclipseFactory", "EclipseSearchResultModel",
    "SolarEclipseModel", "LunarEclipseModel", "LunationFinderFactory",
    "LunationModel", "LunationsCollectionModel", "RetrogradeStationFactory",
    "StationModel", "RetrogradePeriodModel",
    "RetrogradePeriodsCollectionModel",
    "RetrogradeStationsCollectionModel", "SignIngressFactory",
    "IngressModel", "SignPeriodModel", "SignPeriodsCollectionModel",
    "SignIngressesCollectionModel", "MundaneAspectFactory",
    "MundaneAspectModel", "MundaneAspectsCollectionModel",
    "PlanetaryNodesFactory", "PlanetaryNodeModel",
    "PlanetaryNodesCollectionModel", "HeliacalFactory", "HeliacalEventModel",
    "OccultationFactory", "OccultationModel", "RelocatedChartFactory",
    "FixedStarDiscoveryFactory", "FixedStarMetadataModel",
    "PrimaryDirectionsFactory", "PrimaryDirectionModel",
    "SpeculumEntryModel", "AstroCartographyFactory", "ACGLineModel",
    "ACGLinePointModel", "MidpointFactory", "MidpointModel",
    "MidpointAspectModel", "ProgressedPointModel",
    "ProgressedToNatalAspectModel", "SecondaryProgressionFactory",
    "SecondaryProgressionsResultModel", "SolarArcFactory",
    "SolarArcDirectedAspectModel", "SolarArcDirectedPointModel",
    "SolarArcSubjectModel", "AspectsFactory", "RelationshipScoreFactory",
    "HouseComparisonFactory", "DominantsFactory", "DominantStrategy",
    "BaseDominantStrategy", "ZodiacalReleasingFactory",
    "ProfectionsFactory", "FirdariaFactory", "MutualReceptionsFactory",
    "HoraryIndicatorsFactory", "ChartDrawer", "ReportGenerator",
    "KerykeionException", "AstrologicalSubjectModel",
    "CompositeSubjectModel", "KerykeionPointModel", "EphemerisWarningModel",
    "AspectModel", "ChartDataModel", "AngularityModel", "StelliumModel",
    "SingleChartDataModel", "DualChartDataModel", "SingleChartAspectsModel",
    "DualChartAspectsModel", "ElementDistributionModel",
    "QualityDistributionModel", "HouseComparisonModel", "PlanetReturnModel",
    "TransitEventModel", "TransitEventsTimeRangeModel",
    "TransitsTimeRangeModel", "PlanetaryPhenomenaModel",
    "PlanetaryPhenomenaCollectionModel", "MoonPhaseOverviewModel",
    "SunTimesModel", "PlanetaryHourModel", "PlanetaryHoursModel",
    "VoidOfCourseAspectModel", "VoidOfCourseMoonModel",
    "VoidOfCourseWindowModel", "VoidOfCourseWindowsCollectionModel",
    "DominantsModel", "TriplicityLordsModel", "DominantScoreModel",
    "DominantBreakdownItemModel", "ZodiacalReleasingModel", "ZRPeriodModel",
    "ProfectionsModel", "ProfectionYearModel", "FirdariaModel",
    "FirdariaPeriodModel", "FirdariaSubPeriodModel", "MutualReceptionModel",
    "MutualReceptionsModel", "HoraryIndicatorsModel",
    "HorarySignificatorModel", "HoraryConsiderationModel",
    "RelationshipScoreModel", "EphemerisDictModel", "DominantMethod",
    "KerykeionSettingsModel", "to_context", "PTOLEMAIC_ASPECTS",
    "BACKEND_NAME",
]

# Canonical provider for each root name: attribute identity must hold, so
# the root re-export cannot silently substitute a different object.
CANONICAL = {
    "AstrologicalSubjectFactory": "kerykeion.astrological_subject",
    "CompositeSubjectFactory": "kerykeion.composite_subject",
    "PlanetaryReturnFactory": "kerykeion.planetary_returns",
    "ChartDataFactory": "kerykeion.chart_data",
    "EphemerisDataFactory": "kerykeion.ephemeris_data",
    "TransitsTimeRangeFactory": "kerykeion.transits",
    "MoonPhaseDetailsFactory": "kerykeion.moon_phase_details",
    "SunTimesFactory": "kerykeion.sun_times",
    "PlanetaryHoursFactory": "kerykeion.planetary_hours",
    "VoidOfCourseMoonFactory": "kerykeion.void_of_course_moon",
    "PlanetaryPhenomenaFactory": "kerykeion.planetary_phenomena",
    "EclipseFactory": "kerykeion.eclipses",
    "EclipseSearchResultModel": "kerykeion.eclipses",
    "SolarEclipseModel": "kerykeion.eclipses",
    "LunarEclipseModel": "kerykeion.eclipses",
    "LunationFinderFactory": "kerykeion.lunations",
    "LunationModel": "kerykeion.lunations",
    "LunationsCollectionModel": "kerykeion.lunations",
    "RetrogradeStationFactory": "kerykeion.retrograde_stations",
    "StationModel": "kerykeion.retrograde_stations",
    "RetrogradePeriodModel": "kerykeion.retrograde_stations",
    "RetrogradePeriodsCollectionModel": "kerykeion.retrograde_stations",
    "RetrogradeStationsCollectionModel": "kerykeion.retrograde_stations",
    "SignIngressFactory": "kerykeion.sign_ingresses",
    "IngressModel": "kerykeion.sign_ingresses",
    "SignPeriodModel": "kerykeion.sign_ingresses",
    "SignPeriodsCollectionModel": "kerykeion.sign_ingresses",
    "SignIngressesCollectionModel": "kerykeion.sign_ingresses",
    "MundaneAspectFactory": "kerykeion.mundane_aspects",
    "MundaneAspectModel": "kerykeion.mundane_aspects",
    "MundaneAspectsCollectionModel": "kerykeion.mundane_aspects",
    "PlanetaryNodesFactory": "kerykeion.planetary_nodes",
    "PlanetaryNodeModel": "kerykeion.planetary_nodes",
    "PlanetaryNodesCollectionModel": "kerykeion.planetary_nodes",
    "HeliacalFactory": "kerykeion.heliacal",
    "HeliacalEventModel": "kerykeion.heliacal",
    "OccultationFactory": "kerykeion.occultations",
    "OccultationModel": "kerykeion.occultations",
    "RelocatedChartFactory": "kerykeion.relocated_chart",
    "FixedStarDiscoveryFactory": "kerykeion.fixed_stars",
    "FixedStarMetadataModel": "kerykeion.fixed_stars",
    "PrimaryDirectionsFactory": "kerykeion.primary_directions",
    "PrimaryDirectionModel": "kerykeion.primary_directions",
    "SpeculumEntryModel": "kerykeion.primary_directions",
    "AstroCartographyFactory": "kerykeion.astro_cartography",
    "ACGLineModel": "kerykeion.astro_cartography",
    "ACGLinePointModel": "kerykeion.astro_cartography",
    "MidpointFactory": "kerykeion.midpoints",
    "MidpointModel": "kerykeion.midpoints",
    "MidpointAspectModel": "kerykeion.midpoints",
    "ProgressedPointModel": "kerykeion.secondary_progressions",
    "ProgressedToNatalAspectModel": "kerykeion.secondary_progressions",
    "SecondaryProgressionFactory": "kerykeion.secondary_progressions",
    "SecondaryProgressionsResultModel": "kerykeion.secondary_progressions",
    "SolarArcFactory": "kerykeion.secondary_progressions",
    "SolarArcDirectedAspectModel": "kerykeion.secondary_progressions",
    "SolarArcDirectedPointModel": "kerykeion.secondary_progressions",
    "SolarArcSubjectModel": "kerykeion.secondary_progressions",
    "AspectsFactory": "kerykeion.aspects",
    "RelationshipScoreFactory": "kerykeion.relationship_score",
    "HouseComparisonFactory": "kerykeion.house_comparison",
    "DominantsFactory": "kerykeion.dominants",
    "DominantStrategy": "kerykeion.dominants",
    "BaseDominantStrategy": "kerykeion.dominants",
    "ZodiacalReleasingFactory": "kerykeion.zodiacal_releasing",
    "ProfectionsFactory": "kerykeion.profections",
    "FirdariaFactory": "kerykeion.firdaria",
    "MutualReceptionsFactory": "kerykeion.receptions",
    "HoraryIndicatorsFactory": "kerykeion.horary",
    "ChartDrawer": "kerykeion.charts",
    "ReportGenerator": "kerykeion.report",
    "KerykeionException": "kerykeion.schemas",
    "KerykeionSettingsModel": "kerykeion.settings",
    "to_context": "kerykeion.context",
    "PTOLEMAIC_ASPECTS": "kerykeion.predictive",
    "BACKEND_NAME": "kerykeion.ephemeris_backend",
    "DominantMethod": "kerykeion.schemas.literals",
}

SCHEMAS_MODELS = [
    "AstrologicalSubjectModel", "CompositeSubjectModel",
    "KerykeionPointModel", "EphemerisWarningModel", "AspectModel",
    "MoonPhaseOverviewModel", "ChartDataModel", "AngularityModel",
    "StelliumModel", "SingleChartDataModel", "DualChartDataModel",
    "SingleChartAspectsModel", "DualChartAspectsModel",
    "ElementDistributionModel", "QualityDistributionModel",
    "HouseComparisonModel", "PlanetReturnModel", "TransitEventModel",
    "TransitEventsTimeRangeModel", "TransitsTimeRangeModel",
    "PlanetaryPhenomenaModel", "PlanetaryPhenomenaCollectionModel",
    "SunTimesModel", "PlanetaryHourModel", "PlanetaryHoursModel",
    "VoidOfCourseAspectModel", "VoidOfCourseMoonModel",
    "VoidOfCourseWindowModel", "VoidOfCourseWindowsCollectionModel",
    "DominantsModel", "DominantScoreModel", "DominantBreakdownItemModel",
    "TriplicityLordsModel", "ZodiacalReleasingModel", "ZRPeriodModel",
    "ProfectionsModel", "ProfectionYearModel", "FirdariaModel",
    "FirdariaPeriodModel", "FirdariaSubPeriodModel", "MutualReceptionModel",
    "MutualReceptionsModel", "HoraryIndicatorsModel",
    "HorarySignificatorModel", "HoraryConsiderationModel",
    "RelationshipScoreModel", "RelationshipScoreV2Model", "EphemerisDictModel",
]

V5_REMOVED = (
    "AstrologicalSubject",
    "KerykeionChartSVG",
    "NatalAspects",
    "SynastryAspects",
)


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """A Python engine import is an error, not a permitted hidden fallback."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph",
                                           "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
import kerykeion  # noqa: E402


class PublicRootSurfaceTests(unittest.TestCase):
    """Top-level namespace matches the pinned 6.0.3 root contract."""

    def test_all_matches_pin_order(self):
        from public_api_extension_support import root_exports_v7

        self.assertEqual(kerykeion.__all__, root_exports_v7(PIN_ALL))
        self.assertEqual(len(PIN_ALL), 124)
        self.assertEqual(len(set(PIN_ALL)), len(PIN_ALL))

    def test_every_name_resolves(self):
        for name in PIN_ALL:
            self.assertTrue(hasattr(kerykeion, name), name)
            self.assertIn(name, dir(kerykeion), name)

    def test_longitude_exports_keep_their_native_module_identity(self):
        from kerykeion import longitude_events
        from public_api_extension_support import LONGITUDE_EXPORTS

        for name in LONGITUDE_EXPORTS:
            self.assertIs(getattr(kerykeion, name), getattr(longitude_events, name))

    def test_identity_with_canonical_providers(self):
        import importlib

        for name, module_name in CANONICAL.items():
            module = importlib.import_module(module_name)
            self.assertIs(getattr(kerykeion, name),
                          getattr(module, name), name)

    def test_models_identity_with_schemas(self):
        import kerykeion.schemas.models as models

        for name in SCHEMAS_MODELS:
            self.assertIs(getattr(kerykeion, name),
                          getattr(models, name), name)

    def test_removed_v5_names_raise_migration_error(self):
        for name in V5_REMOVED:
            with self.assertRaises(ImportError, msg=name) as ctx:
                getattr(kerykeion, name)
            message = str(ctx.exception)
            self.assertIn("was removed in v6", message)
            self.assertIn("migration", message)

    def test_unknown_name_still_attribute_error(self):
        with self.assertRaises(AttributeError):
            getattr(kerykeion, "DoesNotExistAtThePin")

    def test_version_present(self):
        self.assertIsInstance(kerykeion.__version__, str)
        self.assertTrue(kerykeion.__version__)

    def test_no_python_astronomy_imported(self):
        for engine in ("libephemeris", "swisseph", "skyfield"):
            self.assertNotIn(engine, sys.modules)


if __name__ == "__main__":
    unittest.main()
