"""Run the frozen subject factory using the matching native star SDK."""

from configuration_setter_sdk_support import CONFIGURE, SUBJECT_IMPORT, sdk


# The package root can import discovery transitively. Check its bytes before
# SUBJECT_IMPORT loads the package, not just before the first discovery call.
SUBJECT_STAR_DRIVER = sdk.DRIVER + CONFIGURE + """
discovery_by_facade = {
    'cf0526dccde5d382f764ac73dec0e12a3af4aca13c4b52d7fb14abd20e39f4e2':
        '38c74db41c31663e035da5b92788017678c32a12ce5909e0d7892d83e99e24b8',
    '61c140e641d6b73fb025af726ffce3a5c00f91b05a021eaf022a558845d5a70d':
        '6a82156aad5a054a6faa6c570f00bd276a9b3b85ee8d19440acb0f405d4ad545',
}
discovery_path = source.resolve(strict=True) / 'kerykeion/fixed_stars/factory.py'
if hashlib.sha256(discovery_path.read_bytes()).hexdigest() != discovery_by_facade[facade]:
    raise ValueError('Fixed star factory does not match the reference facade')
""" + SUBJECT_IMPORT + """
from unittest.mock import patch

# The 6.0.3 factory expects a ContextVar token. Only that historical fixture
# needs a bridge; 6.1.1 uses the SDK's TraceToken.reset() directly.
if LIB_SDK_BY_FACADE[facade] == '4.0.0':
    original_start = ephe.start_tracing

    class SourceTraceToken:
        def __init__(self, token):
            self.token = token
            self.var = self

        def reset(self, token):
            assert token is self
            self.token.reset()

    ephe.start_tracing = lambda: SourceTraceToken(original_start())
"""
