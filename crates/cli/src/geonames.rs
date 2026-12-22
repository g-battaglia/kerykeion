//! Native GeoNames transport selection; caching and location policy live in Core.
use kerykeion_core::subjects::location::{
    CitySearchQuery, GeonamesTransport, HttpGeonamesTransport, TimezoneQuery, TransportError,
};
use serde_json::Value;
use std::sync::Arc;

/// One invocation-owned native transport for this lookup.
pub(crate) struct CliGeonamesTransport(Arc<dyn GeonamesTransport + Send + Sync>);
impl std::fmt::Debug for CliGeonamesTransport {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("CliGeonamesTransport")
    }
}
impl CliGeonamesTransport {
    pub(crate) fn with_warning_output<R>(
        &self,
        _output: Option<&dyn crate::warning_output::WarningOutput>,
        operation: impl FnOnce(&dyn GeonamesTransport) -> R,
    ) -> R {
        operation(self)
    }
}
impl GeonamesTransport for CliGeonamesTransport {
    fn cache_namespace(&self) -> String {
        self.0.cache_namespace()
    }
    fn search_city(&self, query: &CitySearchQuery) -> Result<Value, TransportError> {
        self.0.search_city(query)
    }
    fn timezone_for(&self, query: &TimezoneQuery) -> Result<Value, TransportError> {
        self.0.timezone_for(query)
    }
}
pub(crate) fn cli_geonames_transport(_username: Option<&str>, _days: i64) -> CliGeonamesTransport {
    let supplied = crate::invocation_services::current()
        .and_then(|services| services.geonames_transport.clone());
    CliGeonamesTransport(supplied.unwrap_or_else(|| Arc::new(HttpGeonamesTransport::new())))
}
