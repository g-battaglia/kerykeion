//! Call-local diagnostic delivery over the unchanged prepared subject pipeline.
//!
//! Subject diagnostics supply no positions, houses or replacement geometry;
//! they retain the input enrichment flags. Discovery additionally selects the
//! same native v1 star entry used by the public Python facade, feeding its raw
//! outputs to Core's shared scan. The caller owns all diagnostic sink errors.

use kerykeion_core::{
    Result,
    backend::EphemerisBackend,
    foundation::models::Subject,
    subjects::subject::{
        BirthData, PreparedSubject,
        preparation::{SubjectProducer, SubjectProducerEvent},
    },
};

/// Run one prepared calculation with synchronous native diagnostic delivery.
/// Ordered stores and backend errors remain in Core. The successful owned result
/// receives the same public provenance/message presentation as other CLI ingress.
pub(crate) fn calculate<B: EphemerisBackend + ?Sized>(
    backend: &B,
    prepared: &PreparedSubject,
    data: &BirthData,
    diagnostic: &mut dyn FnMut(&str) -> Result<()>,
) -> Result<Subject> {
    let mut producer = Diagnostics { data, diagnostic };
    prepared
        .calculate_with_execution(
            backend,
            kerykeion_core::subjects::subject::SubjectExecution::new(
                &mut |_| Ok(()),
                &mut |_, magnitude| Ok(magnitude),
            )
            .with_producers(Some(&mut producer)),
        )
        .result
        .map(|value| crate::subject_presentation::subject(backend, value))
}

/// Run the unchanged lazy partial-civil owner with immediate diagnostic hooks.
///
/// The Core prefix retains clock, environment, timezone and trace ordering.
/// This adapter supplies only the same native producer/sink as prepared ingress;
/// it never fills civil fields early or replays diagnostics from a final model.
pub(crate) fn calculate_partial<
    B: EphemerisBackend + ?Sized,
    T: kerykeion_core::subjects::location::GeonamesTransport + ?Sized,
>(
    backend: &B,
    data: &BirthData,
    transport: &T,
    diagnostic: &mut dyn FnMut(&str) -> Result<()>,
) -> Result<Subject> {
    let mut producer = Diagnostics { data, diagnostic };
    let getenv = |key: &str| crate::invocation_services::var(key).ok();
    let environment = crate::invocation_services::environment()
        .is_some()
        .then_some(&getenv as &dyn Fn(&str) -> Option<String>);
    kerykeion_core::subjects::subject::create_subject_with_transport_and_services_and_producer(
        backend,
        data,
        transport,
        crate::invocation_services::now_utc,
        environment,
        &mut producer,
    )
    .map(|value| crate::subject_presentation::subject(backend, value))
}

/// Keep native star scanning and the existing process warning selection, while
/// delivering the selected catalog warning through this command's own output.
pub(crate) fn find_prominent_stars(
    subject: &Subject,
    catalog: &[kerykeion_core::sky::fixed_stars::FixedStarMetadata],
    backend: &crate::CliBackend,
    orb: f64,
    profiles: &crate::profiles::StoredProfiles<'_>,
) -> Result<Vec<kerykeion_core::foundation::models::ChartPoint>> {
    kerykeion_core::sky::fixed_stars::find_prominent_stars_with_warnings(
        subject,
        catalog,
        backend,
        orb,
        None,
        &mut |message| profiles.diagnostic(message),
    )
}

/// Borrow only configuration flags and a sink, never the calculation workspace.
struct Diagnostics<'a> {
    data: &'a BirthData,
    diagnostic: &'a mut dyn FnMut(&str) -> Result<()>,
}

impl SubjectProducer for Diagnostics<'_> {
    fn event(&mut self, event: &SubjectProducerEvent) -> Result<()> {
        if let SubjectProducerEvent::Polar(fallback) = event {
            let message = crate::subject_presentation::polar_message(fallback, &self.data.name);
            (self.diagnostic)(&message)?;
        }
        Ok(())
    }

    fn omission_diagnostic(
        &mut self,
        point: &str,
        error: &kerykeion_core::KerykeionError,
    ) -> Result<()> {
        (self.diagnostic)(&format!("Error calculating {point}: {error}"))
    }

    fn gauquelin_requested(&mut self) -> Result<bool> {
        Ok(self.data.calculate_gauquelin)
    }

    fn nutation_requested(&mut self) -> Result<bool> {
        Ok(self.data.calculate_nutation)
    }
}
