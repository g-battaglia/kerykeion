//! Lunar occultation transport through the common configured primary API.
//! Native target admission, resources, clocks and geometry stay producer-owned.
use super::{LibEphemerisBackend, map_body, map_leb_error, unknown_body};
use crate::backend::session::RawOccultationQuery;
use crate::backend::{EngineId, OccultationHit, OccultationKind, OccultationService};
use crate::configuration::settings::BodyId;
use crate::foundation::error::{KerykeionError, Result};

use crate::backend::libephemeris::mapping::diagnostic_body;
use libephemeris_core::api::{
    self as api, ECL_ANNULAR, ECL_ONE_TRY, ECL_PARTIAL, ECL_TOTAL, FLG_SWIEPH,
};
use libephemeris_core::errors::Error as LebError;

/// Raw occultation errors preserve native search and catalogue categories.
///
/// Search details are public validation/exhaustion diagnostics; catalogue errors
/// retain v1 query metadata. Provider, frame and clock failures retain the
/// consumer taxonomy. No failure receives a synthesized event or contact.
#[derive(Debug)]
pub enum RawOccultationError {
    /// Native request validation that the public API classifies as ValueError.
    Value(String),
    /// Native impossible request or exhausted search, with its complete display.
    Search(String),
    /// The selected calculation requires an observer the SDK did not receive.
    MissingObserver {
        /// Complete diagnostic for the rejected request.
        message: String,
        /// Remediation supplied by the native engine.
        suggestion: &'static str,
    },
    /// Native v1 catalogue resolution failure.
    Star(crate::backend::libephemeris::RawStarError),
    /// Uncurated numbered asteroid refused by the actual sealed provider.
    UncuratedAsteroid(i32),
    /// Original fixed-instant stored channel is absent from the sealed image.
    MissingStoredBody(i32),
    /// Native provider, clock, configuration or unsupported-channel failure.
    Calculation(crate::foundation::error::KerykeionError),
}

impl From<KerykeionError> for RawOccultationError {
    fn from(error: KerykeionError) -> Self {
        Self::Calculation(error)
    }
}

/// Preserve public error roles using the original native structured cause.
fn raw_error(
    operation: &str,
    day: f64,
    body: i32,
    star: bool,
    local: bool,
    error: impl std::error::Error + 'static,
) -> RawOccultationError {
    let native = super::mapping::native_cause(&error);
    // Only the primary SDK verdict identifies missing configuration. In particular,
    // do not infer it from a flag: a local search can consume ONE_TRY first.
    match native.map(LebError::primary_error) {
        Some(
            error @ LebError::ConfigurationMissing {
                missing_config: "observer_location",
                suggestion,
            },
        ) => {
            return RawOccultationError::MissingObserver {
                message: error.to_string(),
                suggestion,
            };
        }
        Some(flags @ LebError::UnsupportedFlagCombination { .. }) => {
            return RawOccultationError::Search(flags.to_string());
        }
        _ => {}
    }
    match native {
        Some(
            native @ LebError::InvalidEclipseSearch {
                entry: "geopos" | "planet_occult",
                ..
            },
        ) if !local => RawOccultationError::Value(native.to_string()),
        Some(
            LebError::InvalidEclipseSearch { detail, .. }
            | LebError::EclipseSearchExhausted { detail, .. },
        ) if local => RawOccultationError::Search(detail.clone()),
        Some(
            native @ (LebError::InvalidEclipseSearch { .. }
            | LebError::EclipseSearchExhausted {
                entry: "planet_occult_when_glob" | "planet_occult_when_loc",
                ..
            }),
        ) => RawOccultationError::Search(native.to_string()),
        Some(LebError::EclipseSearchExhausted { detail, .. }) => {
            RawOccultationError::Search(detail.clone())
        }
        Some(LebError::LebBodyNotFound { body_id })
            if !star
                && libephemeris_core::minor_bodies::minor_body_elements(
                    libephemeris_core::positions::remap_ast_offset(*body_id),
                )
                .is_some() =>
        {
            RawOccultationError::MissingStoredBody(*body_id)
        }
        Some(LebError::LebBodyNotFound { .. } | LebError::UnknownBody { .. })
            if !star
                && body >= 10000
                && libephemeris_core::minor_bodies::minor_body_elements(
                    libephemeris_core::positions::remap_ast_offset(body),
                )
                .is_none() =>
        {
            RawOccultationError::UncuratedAsteroid(body)
        }
        _ => RawOccultationError::Calculation(map_leb_error(operation, day, error)),
    }
}

impl LibEphemerisBackend {
    /// Read fixed-instant lunar occultation geography through the native Session.
    ///
    /// The UT1 Julian day, integer body or star query and complete flags reach
    /// the bound Session unchanged. It owns target selection, clocks, positions
    /// and geometry. Return character flags, ten geographic words (longitude
    /// east/latitude north in degrees) and twenty native circumstance words.
    /// Catalog, data, clock, geometry and request errors retain their typed
    /// transport; no event or provider is substituted on failure.
    pub fn lun_occult_where_raw(
        &self,
        julian_day: f64,
        body: i32,
        star_name: Option<&str>,
        flags: i32,
    ) -> std::result::Result<(i32, [f64; 10], [f64; 20]), RawOccultationError> {
        let query = star_name.or_else(|| libephemeris_core::stars::canonical_star_name(body));
        if let Some(name) = query {
            Self::fixed_star_query_v1(name).map_err(RawOccultationError::Star)?;
        }
        let target = crate::backend::libephemeris::mapping::target(body, star_name);
        let value = crate::backend::libephemeris::primary_session(self.context_for(None)?)?
            .lun_occult_where(julian_day, &target, flags)
            .map_err(|error| {
                raw_error(
                    "raw occultation geography",
                    julian_day,
                    body,
                    query.is_some(),
                    false,
                    error,
                )
            })?;
        Ok((value.status, value.geography, value.attributes))
    }

    /// Search a local lunar occultation with complete native times/circumstances.
    ///
    /// The UT-JD seed, integer body or v1 star query, longitude-east/latitude-
    /// north degrees, metre altitude, calculation flags, direction and `one_try`
    /// bind one sealed owner. Negative body numbers fold to the Sun; the Moon
    /// refuses. The bound native SMH clock/nutation and bundled star timescale
    /// supply the native geometry. Numbered minors require their actual remapped
    /// stored channel; no analytical position or different provider is tried.
    ///
    /// Return actual type/visibility/daylight flags, ten UT-day times (maximum,
    /// four contacts, body rise/set and three reserved words), and twenty native
    /// local attributes. Attributes retain fractions/ratio, core width km,
    /// azimuth/true/apparent altitude/separation degrees and native solar tails.
    /// A status0 single-conjunction miss retains the continuation date and zero
    /// attributes. Catalogue, site, coverage, clock and exhausted-search errors
    /// propagate; chart settings are inert and no broader numerical/scientific
    /// or backend-isolation guarantee is added by this transport.
    pub fn lun_occult_when_loc_raw(
        &self,
        query: RawOccultationQuery<'_>,
        geopos: (f64, f64, f64),
    ) -> std::result::Result<(i32, [f64; 10], [f64; 20]), RawOccultationError> {
        let RawOccultationQuery {
            julian_day,
            body,
            star_name,
            flags,
            backward,
            one_try,
        } = query;
        if let Some(name) = star_name {
            Self::fixed_star_query_v1(name).map_err(RawOccultationError::Star)?;
        }
        let target = crate::backend::libephemeris::mapping::target(body, star_name);
        let control = i32::from(backward) | if one_try { ECL_ONE_TRY } else { 0 };
        let value = crate::backend::libephemeris::primary_session(self.context_for(None)?)?
            .lun_occult_when_loc(
                julian_day,
                &target,
                [geopos.0, geopos.1, geopos.2],
                flags,
                control,
            )
            .map_err(|error| {
                raw_error(
                    "raw local lunar occultation",
                    julian_day,
                    body,
                    star_name.is_some(),
                    true,
                    error,
                )
            })?;
        Ok((value.status, value.times, value.attributes))
    }

    /// Search a global lunar occultation through the native public Session.
    ///
    /// Pass the UT1 seed, integer body or original star name, full calculation
    /// flags and type filter unchanged. Bit 0 and ECL_ONE_TRY encode the native backward/single-conjunction controls. The Session owns
    /// target selection, position acquisition and search. Return character flags
    /// and all ten contact/continuation Julian-day words, including native zeros.
    /// Catalog, data, clock, impossible-filter and exhausted-search failures
    /// remain errors; no alternate provider or fabricated event is supplied.
    pub fn lun_occult_when_glob_raw(
        &self,
        query: RawOccultationQuery<'_>,
        ecltype: i32,
    ) -> std::result::Result<(i32, [f64; 10]), RawOccultationError> {
        let RawOccultationQuery {
            julian_day,
            body,
            star_name,
            flags,
            backward,
            one_try,
        } = query;
        if let Some(name) = star_name {
            Self::fixed_star_query_v1(name).map_err(RawOccultationError::Star)?;
        }
        let target = crate::backend::libephemeris::mapping::target(body, star_name);
        let control = i32::from(backward) | if one_try { ECL_ONE_TRY } else { 0 };
        let value = crate::backend::libephemeris::primary_session(self.context_for(None)?)?
            .lun_occult_when_glob(julian_day, &target, flags, ecltype, control)
            .map_err(|error| {
                raw_error(
                    "raw global lunar occultation",
                    julian_day,
                    body,
                    star_name.is_some(),
                    false,
                    error,
                )
            })?;
        Ok((value.status, value.times))
    }
}

/// Neutral body mapping with a useful diagnostic point label; unknown ids
/// refuse before any state acquisition. Physical-body validation is owned by
/// the public factory; no calculated-point substitute is introduced here.
fn occulted_body(body: BodyId, julian_day: f64) -> Result<i32> {
    let point = diagnostic_body(body);
    map_body(body.raw()).ok_or_else(|| unknown_body(point, julian_day, body.raw()))
}

/// Source precedence: total, annular, partial, unknown. Ignore centrality and
/// local visibility bits; do not map hybrid eclipse bits into an occultation.
fn kind(flags: i32) -> OccultationKind {
    if flags & ECL_TOTAL != 0 {
        OccultationKind::Total
    } else if flags & ECL_ANNULAR != 0 {
        OccultationKind::Annular
    } else if flags & ECL_PARTIAL != 0 {
        OccultationKind::Partial
    } else {
        OccultationKind::Other
    }
}

impl OccultationService for LibEphemerisBackend {
    fn engine(&self) -> EngineId {
        EngineId::LibEphemeris
    }

    /// Next lunar occultation of `body` anywhere on Earth after a UT JD.
    ///
    /// Public sealed global serving, filter 0, forward, full walk (not a
    /// single-conjunction probe). Consume `tret[0]` and type only: contacts
    /// have no fields in the source model. Unknown bodies and provider/range
    /// failures error explicitly; there is no lower-precision fallback.
    fn next_occultation_global(
        &self,
        julian_day: f64,
        body: BodyId,
    ) -> Result<Option<OccultationHit>> {
        let body = occulted_body(body, julian_day)?;
        let value = crate::backend::libephemeris::primary_session(self.context_for(None)?)?
            .lun_occult_when_glob(julian_day, &api::Target::Body(body), FLG_SWIEPH, 0, 0)
            .map_err(|error| map_leb_error("global lunar occultation", julian_day, error))?;
        Ok(Some(OccultationHit {
            time_maximum_jd: value.times[0],
            kind: kind(value.status),
        }))
    }

    /// Next lunar occultation visible from the observer after a UT JD.
    ///
    /// Longitude/latitude degrees and 0 m altitude travel explicitly into
    /// the local sealed serving, including its nutation source; observer
    /// state is never installed globally. Full forward walk, reported local
    /// maximum/type only. Non-finite observers and provider/range failures
    /// error; geographic bounds belong to the public factory.
    fn next_occultation_local(
        &self,
        julian_day: f64,
        body: BodyId,
        latitude: f64,
        longitude: f64,
    ) -> Result<Option<OccultationHit>> {
        let body = occulted_body(body, julian_day)?;
        let value = crate::backend::libephemeris::primary_session(self.context_for(None)?)?
            .lun_occult_when_loc(
                julian_day,
                &api::Target::Body(body),
                [longitude, latitude, 0.0],
                FLG_SWIEPH,
                0,
            )
            .map_err(|error| map_leb_error("local lunar occultation", julian_day, error))?;
        Ok(Some(OccultationHit {
            time_maximum_jd: value.times[0],
            kind: kind(value.status),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn classification_keeps_source_precedence_and_unknown() {
        assert_eq!(kind(ECL_TOTAL | ECL_ANNULAR), OccultationKind::Total);
        assert_eq!(kind(ECL_ANNULAR | ECL_PARTIAL), OccultationKind::Annular);
        assert_eq!(kind(ECL_PARTIAL), OccultationKind::Partial);
        assert_eq!(kind(0), OccultationKind::Other);
    }

    #[test]
    fn occultation_projection_preserves_sdk_validation_text_and_local_category() {
        use libephemeris_core::constants::{SUN, VENUS};
        use libephemeris_core::{context::EphemerisContext, events, native::Session};

        let day = 2_451_545.0;
        let session = Session::from_context(EphemerisContext::new());
        let target_error = session
            .planet_occult_when_glob(day, SUN, Some(VENUS), "", 1)
            .unwrap_err();
        let site_error =
            events::parse_geopos(&[], "geopos", events::GEOPOS_SEQUENCE_MESSAGE).unwrap_err();
        for error in [target_error, site_error] {
            let LebError::InvalidEclipseSearch { detail, .. } = &error else {
                panic!("expected the SDK's own request validation");
            };
            let RawOccultationError::Search(local) = raw_error(
                "raw local occultation search",
                day,
                VENUS,
                false,
                true,
                error.clone(),
            ) else {
                panic!("expected the local search category");
            };
            assert_eq!(local, *detail);

            let expected = error.to_string();
            let RawOccultationError::Value(global) = raw_error(
                "raw global occultation search",
                day,
                VENUS,
                false,
                false,
                error,
            ) else {
                panic!("expected the global value category");
            };
            assert_eq!(global, expected);
        }
    }
}
