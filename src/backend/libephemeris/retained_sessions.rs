//! Sessions derived from one admitted context, for as long as it is current.
//!
//! A chart makes dozens of reads in the same frame. Building a session for each
//! copies the context several times, and a changed provider mode also discards
//! the SDK's image dispatch. These sessions live inside [`super::LebPreparation`]
//! and disappear with it, so they never outlive the SDK snapshot they copy.
//! They retain configuration and image handles only, never a calculated value.

use std::sync::Arc;

use libephemeris_core::context::EphemerisContext;
use libephemeris_core::{api, native};

use super::sidereal::RawPositionFrameKey;
use super::{ContextAdmissionError, KerykeionError, LebPreparation, LibEphemerisBackend, Result};

/// Frames retained for each kind of session; charts alternate between few.
const RETAINED_FRAMES: usize = 4;

/// Everything a request adds to the admitted context, compared bit for bit.
#[derive(PartialEq, Eq)]
struct FrameKey {
    owner: RawPositionFrameKey,
    /// Request site in degrees east, degrees north and metres.
    request_site: Option<[u64; 3]>,
}

impl FrameKey {
    fn new(
        backend: &LibEphemerisBackend,
        sidereal: Option<(i32, f64, f64)>,
        request_site: Option<(f64, f64, f64)>,
    ) -> Self {
        Self {
            owner: RawPositionFrameKey::new(backend, sidereal),
            request_site: request_site.map(|(lon, lat, alt)| [lon, lat, alt].map(f64::to_bits)),
        }
    }
}

/// Sessions of one kind, oldest first.
struct Frames<S>(Vec<(FrameKey, Arc<S>)>);

impl<S> Default for Frames<S> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<S> Frames<S> {
    /// Return the session of this frame, or build and retain it.
    /// A failed construction retains nothing.
    fn get_or_build<E>(
        &mut self,
        key: FrameKey,
        build: impl FnOnce() -> std::result::Result<S, E>,
    ) -> std::result::Result<Arc<S>, E> {
        if let Some((_, session)) = self.0.iter().find(|(retained, _)| *retained == key) {
            return Ok(Arc::clone(session));
        }
        let session = Arc::new(build()?);
        if self.0.len() == RETAINED_FRAMES {
            self.0.remove(0);
        }
        self.0.push((key, Arc::clone(&session)));
        Ok(session)
    }
}

/// The derived sessions of one [`LebPreparation`].
#[derive(Default)]
pub(super) struct RetainedSessions {
    /// The admitted context under the provider used outside planetary positions.
    non_planetary: Option<EphemerisContext>,
    /// Planetary positions through the SDK's Auto chain.
    planetary: Frames<native::Session>,
    /// Primary sessions over [`LibEphemerisBackend::context_for`].
    services: Frames<api::Session>,
    /// Native sessions over the same context, for catalog stars.
    stars: Frames<native::Session>,
}

impl LebPreparation {
    /// The admitted context for operations outside the planetary chain.
    ///
    /// Clones of one context share the SDK's image dispatch, which a mode
    /// change discards. Keeping the changed context builds it only once.
    pub(super) fn non_planetary_context(
        &mut self,
        backend: &LibEphemerisBackend,
    ) -> EphemerisContext {
        self.sessions
            .non_planetary
            .get_or_insert_with(|| backend.non_planetary_context(self.context.clone()))
            .clone()
    }
}

impl LibEphemerisBackend {
    /// Apply the owner's frame, then the site of a request that supplies one.
    fn site_context(
        &self,
        admitted: EphemerisContext,
        sidereal: Option<(i32, f64, f64)>,
        request_site: Option<(f64, f64, f64)>,
    ) -> Result<EphemerisContext> {
        let mut context = self.configure_context(admitted, sidereal)?;
        if let Some(observer) = Self::topo_observer(request_site)? {
            context.set_observer(observer);
        }
        Ok(context)
    }

    /// Session equal to one built from [`Self::context_for`] for this selection.
    ///
    /// `request_site` overrides the owner's site when the request supplies one.
    ///
    /// # Errors
    ///
    /// The same admission, observer and builder errors, in the same order.
    pub(super) fn service_session(
        &self,
        sidereal: Option<(i32, f64, f64)>,
        request_site: Option<(f64, f64, f64)>,
    ) -> Result<Arc<api::Session>> {
        let key = FrameKey::new(self, sidereal, request_site);
        self.with_leb_preparation(|prepared| {
            let context = prepared.non_planetary_context(self);
            prepared
                .sessions
                .services
                .get_or_build(key, || {
                    super::primary_session(self.site_context(context, sidereal, request_site)?)
                })
                .map_err(ContextAdmissionError::Calculation)
        })
        .map_err(ContextAdmissionError::into_domain)
    }

    /// The native counterpart of [`Self::service_session`], for catalog stars.
    ///
    /// # Errors
    ///
    /// The same admission, observer and builder errors, in the same order.
    pub(super) fn star_session(
        &self,
        sidereal: Option<(i32, f64, f64)>,
        request_site: Option<(f64, f64, f64)>,
    ) -> Result<Arc<native::Session>> {
        let key = FrameKey::new(self, sidereal, request_site);
        self.with_leb_preparation(|prepared| {
            let context = prepared.non_planetary_context(self);
            prepared
                .sessions
                .stars
                .get_or_build(key, || {
                    let context = self.site_context(context, sidereal, request_site)?;
                    native::SessionBuilder::from_context(context)
                        .build()
                        .map_err(|error| KerykeionError::InvalidConfiguration(error.to_string()))
                })
                .map_err(ContextAdmissionError::Calculation)
        })
        .map_err(ContextAdmissionError::into_domain)
    }

    /// Session for center-free positions through the SDK's Auto chain.
    ///
    /// `request_site` overrides the owner's site, as a topocentric chart does.
    ///
    /// # Errors
    ///
    /// The same admission and observer errors as a session built per request.
    pub(super) fn planetary_session(
        &self,
        sidereal: Option<(i32, f64, f64)>,
        request_site: Option<(f64, f64, f64)>,
    ) -> Result<Arc<native::Session>> {
        let key = FrameKey::new(self, sidereal, request_site);
        self.with_leb_preparation(|prepared| {
            let admitted = &prepared.context;
            prepared
                .sessions
                .planetary
                .get_or_build(key, || {
                    let mut context =
                        self.site_context(admitted.clone(), sidereal, request_site)?;
                    if self.runtime.is_none() {
                        context = context.with_jpl_data_dir(
                            self.lifecycle
                                .auto_local_directory()
                                .map(std::path::PathBuf::from),
                        );
                    }
                    Ok(native::Session::from_context(context))
                })
                .map_err(ContextAdmissionError::Calculation)
        })
        .map_err(ContextAdmissionError::into_domain)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use libephemeris_core::constants::{FLG_SPEED, FLG_SWIEPH, MARS, SIDM_LAHIRI};

    const DAY: f64 = 2_451_545.0;
    const LAHIRI: Option<(i32, f64, f64)> = Some((SIDM_LAHIRI, 0.0, 0.0));
    const ROME: (f64, f64, f64) = (12.5, 41.9, 50.0);

    fn backend() -> LibEphemerisBackend {
        LibEphemerisBackend::with_native_sources(
            libephemeris_core::config::ConfigurationSources::load(
                std::collections::BTreeMap::new(),
                None,
                None,
            ),
            "auto",
        )
        .unwrap()
    }

    /// Reuse must follow the SDK's own snapshot and every request setting.
    #[test]
    fn sessions_are_reused_only_for_one_snapshot_and_frame() {
        let mut backend = backend();
        let planetary = backend.planetary_session(None, None).unwrap();
        let service = backend.service_session(None, None).unwrap();
        assert!(Arc::ptr_eq(
            &planetary,
            &backend.planetary_session(None, None).unwrap()
        ));
        assert!(Arc::ptr_eq(
            &service,
            &backend.service_session(None, None).unwrap()
        ));

        for (sidereal, site) in [(LAHIRI, None), (None, Some(ROME)), (LAHIRI, Some(ROME))] {
            let other = backend.planetary_session(sidereal, site).unwrap();
            assert!(!Arc::ptr_eq(&planetary, &other));
            assert_eq!(other.context().observer().is_some(), site.is_some());
        }
        assert!(!Arc::ptr_eq(
            &service,
            &backend.service_session(LAHIRI, None).unwrap()
        ));

        // Any SDK configuration edit retires the snapshot and its sessions.
        backend
            .runtime
            .as_ref()
            .unwrap()
            .set_lapse_rate(Some(0.007));
        let edited = backend.planetary_session(None, None).unwrap();
        assert!(!Arc::ptr_eq(&planetary, &edited));
        assert_eq!(edited.context().lapse_rate_override(), Some(0.007));
        assert!(!Arc::ptr_eq(
            &service,
            &backend.service_session(None, None).unwrap()
        ));

        // Raw owner settings are part of the frame.
        backend.set_topo(ROME.0, ROME.1, ROME.2);
        let sited = backend.planetary_session(None, None).unwrap();
        assert!(sited.context().observer().is_some());
        backend.reset_session().unwrap();
        let cleared = backend.planetary_session(None, None).unwrap();
        assert!(cleared.context().observer().is_none());

        backend.close();
        assert!(backend.planetary_session(None, None).is_err());
        assert!(backend.service_session(None, None).is_err());
    }

    /// Reuse serves the words of a session built for one read, in any order.
    #[test]
    fn retained_sessions_serve_the_words_of_disposable_ones() {
        let backend = backend();
        let flags = FLG_SWIEPH | FLG_SPEED;
        for _ in 0..2 {
            for (sidereal, site) in [(None, None), (LAHIRI, None), (None, Some(ROME))] {
                let mut context = backend
                    .configure_context(backend.base_context().unwrap(), sidereal)
                    .unwrap();
                if let Some(observer) = LibEphemerisBackend::topo_observer(site).unwrap() {
                    context.set_observer(observer);
                }
                let expected = native::Session::from_context(context)
                    .calc_ut(DAY, MARS, flags)
                    .unwrap();
                let actual = backend
                    .planetary_session(sidereal, site)
                    .unwrap()
                    .calc_ut(DAY, MARS, flags)
                    .unwrap();
                assert_eq!(
                    actual.values.map(f64::to_bits),
                    expected.values.map(f64::to_bits)
                );
            }
        }
    }

    #[test]
    fn only_a_few_frames_are_retained() {
        let backend = backend();
        let first = backend.planetary_session(None, None).unwrap();
        for step in 0..RETAINED_FRAMES {
            let site = (step as f64, 0.0, 0.0);
            backend.planetary_session(None, Some(site)).unwrap();
        }
        assert!(!Arc::ptr_eq(
            &first,
            &backend.planetary_session(None, None).unwrap()
        ));
        let prepared = backend.leb_context.lock().unwrap();
        let retained = &prepared.as_ref().unwrap().sessions.planetary.0;
        assert_eq!(retained.len(), RETAINED_FRAMES);
    }
}
