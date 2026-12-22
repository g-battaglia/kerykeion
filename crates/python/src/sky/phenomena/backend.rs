//! One captured ephemeris scope for typed phenomena and node/apsis services.
use crate::convert::{
    callback_error, core_error,
    ephe::{CapturedEphe, CapturedPositions, EphemerisHandle},
};
use kerykeion_core::backend::session::configuration::SessionConfiguration;
use kerykeion_core::{
    KerykeionError, Result,
    backend::{NodesApsidesData, NodesMethod, PhenomenaData},
    configuration::settings::BodyId,
};
use pyo3::prelude::*;

pub(crate) struct EventBackend<'a, 'py> {
    captured: &'a CapturedEphe<'py>,
    positions: CapturedPositions<'a, 'py>,
    node_flags: i32,
    methods: [i32; 2],
}
impl<'a, 'py> EventBackend<'a, 'py> {
    pub(crate) fn new(
        captured: &'a CapturedEphe<'py>,
        configuration: SessionConfiguration,
        methods: [i32; 2],
    ) -> PyResult<Self> {
        let provider = &captured.provider;
        // A closed native handle has no captured owner. Refuse before creating
        // a calculation scope whose cleanup could mask the lifecycle error.
        if captured.owner.is_none()
            && let Ok(handle) = provider.cast::<EphemerisHandle>()
        {
            handle.get().require_open(provider.py())?;
        }
        let sidereal =
            if configuration.zodiac_type.as_deref() == Some("Sidereal") || methods != [0, 0] {
                provider.getattr("FLG_SIDEREAL")?.extract::<i32>()?
            } else {
                0
            };
        let flags = provider.getattr("FLG_SWIEPH")?.extract::<i32>()?
            | provider.getattr("FLG_SPEED")?.extract::<i32>()?
            | if configuration.zodiac_type.as_deref() == Some("Sidereal") {
                sidereal
            } else {
                0
            };
        Ok(Self {
            captured,
            positions: captured.positions(flags, configuration)?,
            node_flags: flags & !sidereal,
            methods,
        })
    }
    pub(crate) fn ayanamsa(&self, day: f64) -> PyResult<f64> {
        self.positions.ayanamsa_ex_ut(day)
    }
    pub(crate) fn finish(self) -> PyResult<()> {
        self.positions.finish()
    }
    fn recoverable(&self, error: &KerykeionError) -> bool {
        core_error(self.captured.provider.py(), error.clone())
            .is_instance_of::<pyo3::exceptions::PyException>(self.captured.provider.py())
    }
}
impl kerykeion_core::sky::phenomena::PhenomenaSource for EventBackend<'_, '_> {
    fn phenomena(&self, day: f64, body: BodyId) -> Result<PhenomenaData> {
        let raw = self
            .positions
            .pheno_ut(day, body.0)
            .map_err(callback_error)?;
        Ok(PhenomenaData {
            phase_angle: raw[0],
            phase: raw[1],
            elongation: raw[2],
            apparent_diameter: raw[3],
            apparent_magnitude: raw[4],
        })
    }
    fn longitude(&self, day: f64, body: BodyId) -> Result<f64> {
        let (words, _) = self
            .positions
            .calc_ut(day, body.0)
            .map_err(callback_error)?;
        words.first().copied().ok_or_else(|| {
            callback_error(pyo3::exceptions::PyIndexError::new_err(
                "position coordinate sequence is empty",
            ))
        })
    }
    fn recoverable(&self, error: &KerykeionError) -> bool {
        EventBackend::recoverable(self, error)
    }
}
impl kerykeion_core::sky::planetary_nodes::NodesSource for EventBackend<'_, '_> {
    fn nodes(&self, day: f64, body: BodyId, method: NodesMethod) -> Result<NodesApsidesData> {
        let raw = self
            .positions
            .nod_aps_ut(
                day,
                body.0,
                match method {
                    NodesMethod::Mean => self.methods[0],
                    NodesMethod::Osculating => self.methods[1],
                },
                self.node_flags,
            )
            .map_err(callback_error)?;
        Ok(NodesApsidesData {
            ascending_longitude: raw[0],
            descending_longitude: raw[1],
            perihelion_longitude: raw[2],
            aphelion_longitude: raw[3],
        })
    }
    fn recoverable(&self, error: &KerykeionError) -> bool {
        EventBackend::recoverable(self, error)
    }
}

/// Cleanup always runs; an actual cleanup failure keeps the original context.
pub(crate) fn complete<T>(
    py: Python<'_>,
    result: Result<T>,
    backend: EventBackend<'_, '_>,
) -> PyResult<T> {
    let result = result.map_err(|error| core_error(py, error));
    match (result, backend.finish()) {
        (Ok(value), Ok(())) => Ok(value),
        (Err(error), Ok(())) => Err(error),
        (result, Err(cleanup)) => {
            if let Err(error) = result {
                cleanup.set_context(py, Some(error));
            }
            Err(cleanup)
        }
    }
}
pub(crate) fn warning(py: Python<'_>, logger: &str, message: &str) -> Result<()> {
    crate::diagnostics::python_logger(py, logger)
        .and_then(|logger| logger.call_method1("warning", (message,)))
        .map(|_| ())
        .map_err(callback_error)
}
