//! Typed occultation input snapshots, native ephemeris calls and public model projection.
use kerykeion_core::backend::session::RawOccultationQuery;
use std::cell::RefCell;

use crate::convert::{
    callback_error, core_error,
    ephe::{CapturedEphe, CapturedPositions},
};
use kerykeion_core::backend::OccultationKind;
use kerykeion_core::backend::libephemeris::LibEphemerisBackend;
use kerykeion_core::backend::session::configuration::SessionConfiguration;
use kerykeion_core::configuration::settings::BodyId;
use kerykeion_core::sky::occultations::{
    self as core, OccultationEphemeris, OccultationScanHit, OccultedBody,
};
use kerykeion_core::{KerykeionError, Result};
use pyo3::{
    exceptions::{PyException, PyNotImplementedError},
    prelude::*,
    types::{PyBool, PyDict, PyInt, PyList, PyString},
};

struct Provider<'a, 'py> {
    captured: &'a CapturedEphe<'py>,
    scope: RefCell<Option<CapturedPositions<'a, 'py>>>,
    planets: Vec<(String, i32)>,
    base: i32,
    speed: i32,
}
impl<'a, 'py> Provider<'a, 'py> {
    fn configure(&self) -> Result<()> {
        let scope = self
            .captured
            .positions(self.base | self.speed, SessionConfiguration::default())
            .map_err(callback_error)?;
        self.scope.replace(Some(scope));
        Ok(())
    }
    fn finish(&self) -> PyResult<()> {
        let scope = self.scope.borrow_mut().take();
        scope.map(CapturedPositions::finish).transpose().map(|_| ())
    }
    fn acquisition_error(&self, local: bool, jd: f64, error: PyErr) -> KerykeionError {
        let py = self.captured.provider.py();
        if !error.is_instance_of::<PyException>(py) {
            return callback_error(error);
        }
        let detail = match error
            .value(py)
            .str()
            .and_then(|text| text.extract::<String>())
        {
            Ok(value) => value,
            Err(error) => return callback_error(error),
        };
        core::search_failure(
            if local { "Local" } else { "Global" },
            jd,
            &detail,
            callback_error(error),
        )
    }
    fn hit(&self, flags: i32, maximum: f64) -> Option<OccultationScanHit> {
        if flags == 0 || maximum == 0.0 {
            return None;
        }
        Some(OccultationScanHit {
            kind: if flags & 4 != 0 {
                OccultationKind::Total
            } else if flags & 8 != 0 {
                OccultationKind::Annular
            } else if flags & 16 != 0 {
                OccultationKind::Partial
            } else {
                OccultationKind::Other
            },
            time_maximum_jd: maximum,
        })
    }
    fn raw(
        &self,
        jd: f64,
        body: BodyId,
        site: Option<(f64, f64)>,
    ) -> Result<Option<OccultationScanHit>> {
        let name = if site.is_some() {
            "lun_occult_when_loc"
        } else {
            "lun_occult_when_glob"
        };
        if self.captured.original(name) {
            if let Some(result) = self.captured.with_native_leb(|backend| {
                if let Some((latitude, longitude)) = site {
                    backend
                        .lun_occult_when_loc_raw(
                            RawOccultationQuery {
                                julian_day: jd,
                                body: body.0,
                                star_name: None,
                                flags: self.base,
                                backward: false,
                                one_try: false,
                            },
                            (longitude, latitude, 0.0),
                        )
                        .map(|(flags, times, _)| (flags, times[0]))
                } else {
                    backend
                        .lun_occult_when_glob_raw(
                            RawOccultationQuery {
                                julian_day: jd,
                                body: body.0,
                                star_name: None,
                                flags: self.base,
                                backward: false,
                                one_try: false,
                            },
                            0,
                        )
                        .map(|(flags, times)| (flags, times[0]))
                }
            }) {
                return result
                    .and_then(|value| value.map_err(crate::errors::native_occultation_error))
                    .map(|(flags, maximum)| self.hit(flags, maximum))
                    .map_err(|error| self.acquisition_error(site.is_some(), jd, error));
            }
            return Err(callback_error(PyNotImplementedError::new_err(
                "the captured owner has no typed native occultation service",
            )));
        }
        // Source handles only acquisition and tuple assignment. Slot conversion
        // and calendar/model errors retain their original boundary afterwards.
        let (flags, times) = (|| -> PyResult<_> {
            let operation = self.captured.operation(name)?;
            let value = if let Some((latitude, longitude)) = site {
                operation.call1((jd, body.0, (longitude, latitude, 0.0), self.base, false))?
            } else {
                operation.call1((jd, body.0, self.base, 0, false))?
            };
            let values = crate::canonical::unpack(&value, if site.is_some() { 3 } else { 2 })?;
            Ok((values[0].clone(), values[1].clone()))
        })()
        .map_err(|error| self.acquisition_error(site.is_some(), jd, error))?;
        let flags = flags.extract::<i32>().map_err(callback_error)?;
        if flags == 0 {
            return Ok(None);
        }
        let maximum = times
            .get_item(0)
            .and_then(|value| value.extract::<f64>())
            .map_err(callback_error)?;
        Ok(self.hit(flags, maximum))
    }
}
impl OccultationEphemeris for Provider<'_, '_> {
    fn resolve_body(&self, target: &OccultedBody) -> Result<(i32, String)> {
        core::resolve_occulted_body_with_planets(target, &self.planets)
    }
    fn body_name(&self, body: BodyId, _: &str) -> Result<String> {
        if self.captured.original("get_planet_name") {
            if self
                .captured
                .with_native_leb(|_| ())
                .transpose()
                .map_err(callback_error)?
                .is_some()
            {
                return Ok(LibEphemerisBackend::planet_name(body.0));
            }
            return Err(callback_error(PyNotImplementedError::new_err(
                "the captured owner has no typed native body-name service",
            )));
        }
        self.captured
            .operation("get_planet_name")
            .and_then(|operation| operation.call1((body.0,)))
            .and_then(|value| value.extract())
            .map_err(callback_error)
    }
    fn iso_utc(&self, jd: f64) -> Result<String> {
        kerykeion_core::techniques::predictive::jd_to_iso_utc_with_calendar(self.captured, jd)
    }
    fn wrap_search_error(&self) -> bool {
        false
    }
    fn next_global(&self, jd: f64, body: BodyId) -> Result<Option<OccultationScanHit>> {
        self.raw(jd, body, None)
    }
    fn next_local(
        &self,
        jd: f64,
        body: BodyId,
        latitude: f64,
        longitude: f64,
    ) -> Result<Option<OccultationScanHit>> {
        self.raw(jd, body, Some((latitude, longitude)))
    }
}

#[pyfunction]
#[pyo3(signature = (*, julian_day, body, count, site, planets, model))]
fn occultations_search<'py>(
    julian_day: &Bound<'py, PyAny>,
    body: &Bound<'py, PyAny>,
    count: i64,
    site: Option<(f64, f64)>,
    planets: &Bound<'py, PyDict>,
    model: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyList>> {
    let py = julian_day.py();
    let jd = kerykeion_core::techniques::predictive::admit_julian_day(
        julian_day.extract::<f64>().ok(),
        "julian_day",
    )
    .map_err(|error| core_error(py, error))?;
    let target = if body.is_instance_of::<PyString>() {
        OccultedBody::Name(body.extract()?)
    } else if body.is_instance_of::<PyInt>() && !body.is_instance_of::<PyBool>() {
        let id = body.extract::<i64>()?;
        i32::try_from(id)
            .map(OccultedBody::Id)
            .unwrap_or(OccultedBody::InvalidId(id))
    } else {
        OccultedBody::InvalidType(body.get_type().name()?.extract()?)
    };
    let captured = CapturedEphe::capture(py)?;
    let provider = Provider {
        captured: &captured,
        scope: RefCell::new(None),
        planets: planets
            .iter()
            .map(|(name, id)| Ok((name.extract()?, id.extract()?)))
            .collect::<PyResult<_>>()?,
        base: captured.provider.getattr("FLG_SWIEPH")?.extract()?,
        speed: captured.provider.getattr("FLG_SPEED")?.extract()?,
    };
    let result = (|| {
        let rows = core::search_with_context(&provider, jd, &target, count, site, &|| {
            provider.configure()
        })
        .map_err(|error| core_error(py, error))?;
        let output = PyList::empty(py);
        for row in rows {
            let fields = pythonize::pythonize(py, &row)?;
            output.append(crate::convert::models::validate_registered_model(
                model.as_any(),
                fields.as_any(),
            )?)?;
        }
        Ok(output)
    })();
    match (result, provider.finish()) {
        (Ok(value), Ok(())) => Ok(value),
        (Err(error), Ok(())) | (Ok(_), Err(error)) => Err(error),
        (Err(original), Err(cleanup)) => {
            cleanup.set_context(py, Some(original));
            Err(cleanup)
        }
    }
}
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(occultations_search, module)?)?;
    Ok(())
}
