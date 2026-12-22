"""Fixed stars.

Conjunction discovery for catalog fixed stars against natal points,
computed through the shared native ephemeris boundary (no Python
astronomy engine), plus the read-only catalog accessor and metadata
model. The pure ``star_slug`` helper stays as the local addition the
charts distribution utilities need.

The main entry points are:
    - FixedStarDiscoveryFactory
    - FixedStarCatalog
    - FixedStarMetadataModel
"""

from .catalog import FixedStarCatalog, FixedStarMetadataModel, star_slug
from .factory import FixedStarDiscoveryFactory

__all__ = ["FixedStarCatalog", "FixedStarMetadataModel", "FixedStarDiscoveryFactory"]
