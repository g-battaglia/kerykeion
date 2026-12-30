"""Public exports, canonical lazy class identities and package diagnostics."""

from __future__ import annotations

import contextlib
import importlib
import inspect
import io
import json
import os
from pathlib import Path
import sys
import typing
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from failures import qualified_exception_class
from compatibility_paths import real_backend, SOURCE_PYTHON, SOURCE_REPOSITORY, SOURCE_ROOT
from documentation_additions_support import reference_docstring
from public_api_extension_support import LONGITUDE_EXPORTS, root_exports_v7

ROOT = Path(__file__).resolve().parents[2]

FEATURE_MODELS = (
    ('RelationshipScoreV2Model', 'kerykeion.relationship_score.v2.models'),
    ('ScoreContactV2Model', 'kerykeion.relationship_score.v2.models'),
    ('ScoreMetadataV2Model', 'kerykeion.relationship_score.v2.models'),
    ('LunationModel', 'kerykeion.lunations.factory'),
    ('LunationsCollectionModel', 'kerykeion.lunations.factory'),
    ('StationModel', 'kerykeion.retrograde_stations.factory'),
    ('RetrogradeStationsCollectionModel', 'kerykeion.retrograde_stations.factory'),
    ('RetrogradePeriodModel', 'kerykeion.retrograde_stations.factory'),
    ('RetrogradePeriodsCollectionModel', 'kerykeion.retrograde_stations.factory'),
    ('IngressModel', 'kerykeion.sign_ingresses.factory'),
    ('SignIngressesCollectionModel', 'kerykeion.sign_ingresses.factory'),
    ('SignPeriodModel', 'kerykeion.sign_ingresses.factory'),
    ('SignPeriodsCollectionModel', 'kerykeion.sign_ingresses.factory'),
    ('MundaneAspectModel', 'kerykeion.mundane_aspects.factory'),
    ('MundaneAspectsCollectionModel', 'kerykeion.mundane_aspects.factory'),
    ('MidpointModel', 'kerykeion.midpoints.factory'),
    ('MidpointAspectModel', 'kerykeion.midpoints.factory'),
    ('ProgressedPointModel', 'kerykeion.secondary_progressions.factory'),
    ('ProgressedToNatalAspectModel', 'kerykeion.secondary_progressions.factory'),
    ('SecondaryProgressionsResultModel', 'kerykeion.secondary_progressions.factory'),
    ('SolarArcDirectedAspectModel', 'kerykeion.secondary_progressions.solar_arc'),
    ('SolarArcDirectedPointModel', 'kerykeion.secondary_progressions.solar_arc'),
    ('SolarArcSubjectModel', 'kerykeion.secondary_progressions.solar_arc'),
    ('SolarEclipseModel', 'kerykeion.eclipses.factory'),
    ('LunarEclipseModel', 'kerykeion.eclipses.factory'),
    ('EclipseSearchResultModel', 'kerykeion.eclipses.factory'),
    ('OccultationModel', 'kerykeion.occultations.factory'),
    ('HeliacalEventModel', 'kerykeion.heliacal.factory'),
    ('PlanetaryNodeModel', 'kerykeion.planetary_nodes.factory'),
    ('PlanetaryNodesCollectionModel', 'kerykeion.planetary_nodes.factory'),
    ('PrimaryDirectionModel', 'kerykeion.primary_directions.factory'),
    ('SpeculumEntryModel', 'kerykeion.primary_directions.factory'),
    ('ACGLineModel', 'kerykeion.astro_cartography.factory'),
    ('ACGLinePointModel', 'kerykeion.astro_cartography.factory'),
    ('FixedStarMetadataModel', 'kerykeion.fixed_stars.catalog'),
)


def package_exports():
    from kerykeion import dominants, ephemeris_backend, geonames, report
    from kerykeion.charts import spreading
    from kerykeion.dominants import base, strategies
    from kerykeion.dominants.strategies import almuten_figuris, elemental, modern
    from kerykeion.ephemeris_backend import backend
    from kerykeion.geonames import fetcher
    from kerykeion.report import generator

    strategy_owners = {"AlmutenFigurisStrategy": almuten_figuris,
                       "ElementalBalanceStrategy": elemental, "ModernDominantStrategy": modern}
    packages = (
        (dominants, {"Category": base, "BreakdownItem": base, **dict.fromkeys(strategy_owners, strategies)}),
        (strategies, strategy_owners),
        (ephemeris_backend, {"HouseRing": backend, "POLAR_HOUSES_ERROR_TYPES": backend}),
        (geonames, dict.fromkeys(geonames.__all__, fetcher)),
        (report, dict.fromkeys(report.__all__, generator)),
        (spreading, {}),
    )
    result = {}
    for package, owners in packages:
        result[package.__name__] = {
            "all": package.__all__,
            "identity": {name: getattr(package, name) is getattr(owner, name)
                         for name, owner in owners.items()},
        }
        assert all(result[package.__name__]["identity"].values())
    result["report_aliases"] = {
        "SubjectLike": [f"{model.__module__}.{model.__qualname__}"
                        for model in typing.get_args(report.SubjectLike)],
        "LiteralReportKind": list(typing.get_args(report.LiteralReportKind)),
    }
    return result


def snapshot():
    import kerykeion
    from kerykeion import schemas
    from kerykeion.schemas.exceptions import KerykeionException

    output = {}
    for name in ('AstrologicalSubject', 'KerykeionChartSVG', 'NatalAspects',
                 'SynastryAspects', 'missing_public_export', "Ve'nus", 'α\n\t"\\'):
        for label, hook in (('package', kerykeion.__getattr__),
                            ('schemas', schemas.__getattr__)):
            try:
                hook(name)
            except Exception as error:
                output[label + '/' + name] = [type(error).__module__, type(error).__name__, str(error)]
            else:
                raise AssertionError('missing export unexpectedly resolved')

    for name, home in FEATURE_MODELS:
        model = schemas.__getattr__(name)
        original = getattr(importlib.import_module(home), name)
        output['model/' + name] = [
            model is original, getattr(schemas, name) is original,
            model.__module__, model.__name__, list(model.model_fields),
        ]
        if home == 'kerykeion.relationship_score.v2.models':
            output['score/' + name] = [
                getattr(kerykeion.relationship_score, name) is original,
                name in dir(kerykeion.relationship_score),
                model.model_json_schema(),
            ]
    output['score/all'] = kerykeion.relationship_score.__all__
    output['package/all'] = kerykeion.__all__
    output['schemas/all'] = schemas.__all__
    output['schemas/dir'] = [name for name in schemas.__dir__() if not name.startswith('_')]
    output['schemas/builtin_dir'] = [name for name in dir(schemas) if not name.startswith('_')]
    output['package/public_dir'] = [name for name in dir(kerykeion) if not name.startswith('_')]
    for label, value in (
        ('package/getattr', kerykeion.__getattr__),
        ('schemas/getattr', schemas.__getattr__),
        ('schemas/dir', schemas.__dir__),
        ('exception', KerykeionException),
        ('exception/init', KerykeionException.__init__),
    ):
        document = inspect.getdoc(value)
        if label in ('package/getattr', 'schemas/getattr', 'schemas/dir'):
            path, symbol = {
                'package/getattr': ('python/kerykeion/__init__.py', '__getattr__'),
                'schemas/getattr': ('python/kerykeion/schemas/__init__.py', '__getattr__'),
                'schemas/dir': ('python/kerykeion/schemas/__init__.py', '__dir__'),
            }[label]
            document = reference_docstring(path, symbol, document)
        output['declaration/' + label] = [str(inspect.signature(value)), document]
    for index, message in enumerate(('diagnostic', '', None, 12, ['diagnostic'])):
        error = KerykeionException(message)
        output['exception/' + str(index)] = qualified_exception_class(type(error))
    return output


class ExportsDifferential(unittest.TestCase):
    def compare_exports(self, mode):
        sys.path.insert(0, str(ROOT))
        from tools.rust_core.differential import run_children

        commands = {
            'source': [str(SOURCE_PYTHON), '-B', str(Path(__file__).resolve()), mode, str(SOURCE_ROOT)],
            'candidate': [sys.executable, '-B', str(Path(__file__).resolve()), mode],
        }
        result = run_children(commands, dict(os.environ, KERYKEION_BACKEND=real_backend()), parallel=False)
        return [json.loads(result[name]) for name in ('source', 'candidate')]

    def test_public_exports_match_reference(self):
        source, candidate = self.compare_exports('--snapshot')
        # The versioned exports are exact and ordered. Every
        # unrelated root name and schema declaration retains its old comparator.
        source['package/all'] = root_exports_v7(source['package/all'])
        source['score/all'] += ['RelationshipScoreFactoryV1', 'RelationshipScoreFactoryV2']
        source['package/public_dir'] = sorted(source['package/public_dir'] + [
            'longitude_events', *LONGITUDE_EXPORTS,
            'RelationshipScoreFactoryV1', 'RelationshipScoreFactoryV2', 'RelationshipScoreV2Model'])
        self.assertEqual(set(source), set(candidate))
        for name in source:
            with self.subTest(case=name):
                self.assertEqual(source[name], candidate[name])

    def test_package_export_order_owner_identity_and_report_aliases(self):
        source, candidate = self.compare_exports('--package-exports')
        self.assertEqual(candidate, source)


if __name__ == '__main__':
    snapshots = {'--snapshot': snapshot, '--package-exports': package_exports}
    if len(sys.argv) > 1 and sys.argv[1] in snapshots:
        sys.path.insert(0, str(ROOT))
        if len(sys.argv) > 2:
            from tools.rust_core.differential import verify_source
            source = Path(sys.argv[2])
            verify_source(source, SOURCE_REPOSITORY)
            sys.path.insert(0, str(source))
        else:
            from installed_differential import snapshot_package_root
            sys.path.insert(0, str(snapshot_package_root(ROOT)))
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            output = snapshots[sys.argv[1]]()
        print(json.dumps(output, ensure_ascii=False))
    else:
        unittest.main()
