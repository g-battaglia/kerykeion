//! Fluent subject requests using a borrowed, explicitly configured backend.
//!
//! Python-style creation routes become lazy Rust builders: choose a civil,
//! ISO-UTC or current-time entry, set options, then consume the request with
//! [`SubjectBuilder::build`] or [`SubjectBuilder::build_checked`].

use crate::Result;
use crate::backend::EphemerisBackend;
use crate::foundation::enums::ZodiacType;
use crate::foundation::models::Subject;
use crate::foundation::points::AstrologicalPoint;
use crate::foundation::systems::{HouseSystem, Perspective, SiderealMode};
use crate::subjects::location::{GeonamesTransport, SealedTransport};
use crate::subjects::subject::{self, BirthData, CurrentData, IsoUtcData};
use chrono::{DateTime, Datelike, NaiveDateTime, Timelike, Utc};

/// Create lazy subject builders using Python-familiar route names.
///
/// The factory borrows a configured backend and optional location transport;
/// neither is owned or reconfigured by construction. Builders can outlive the
/// factory value, but not the borrowed services. Setters only collect inputs:
/// calculations, timezone resolution, location lookup and clock sampling occur
/// during the consuming build call. Results are owned [`Subject`] models, not
/// views into this factory. Adapter thread-safety/lifecycle rules still apply.
///
/// Convenience entries (`birth_data`, `iso_utc_time`, `current_time`) default to
/// online lookup enabled, tropical zodiac, Placidus houses, apparent geocentric
/// perspective and lunar-phase calculation enabled; other optional enrichments
/// are off. Complete coordinates/timezone need no network; missing location
/// data requires [`Self::with_transport`], otherwise [`SealedTransport`] refuses
/// the lookup. The `*_options` entries preserve their inputs instead, including
/// [`BirthData::default`]'s offline flag.
///
/// # Example
///
/// This build/render flow needs a configured backend with its ephemeris resources
/// and an installed `Europe/Rome` timezone; it is not a data-free example.
///
/// ```no_run
/// use chrono::NaiveDateTime;
/// use kerykeion_core::{AstrologicalSubjectFactory, ChartDataFactory, ChartDrawer};
/// # fn draw(backend: &impl kerykeion_core::backend::EphemerisBackend) -> Result<(), Box<dyn std::error::Error>> {
/// // Backend/resource setup is deliberately supplied by the calling application.
/// let local: NaiveDateTime = "1990-06-15T12:30:00".parse()?;
/// let subject = AstrologicalSubjectFactory::new(backend).birth_data("Ada", local)
///     .latitude(45.13).longitude(10.02).timezone("Europe/Rome").online(false).build()?;
/// let data = ChartDataFactory::new().natal(&subject)?;
/// let svg = ChartDrawer::new(&data)?.render()?.svg;
/// assert!(svg.contains("<svg"));
/// # Ok(()) }
/// ```
pub struct AstrologicalSubjectFactory<'a, B: EphemerisBackend + ?Sized> {
    backend: &'a B,
    transport: Option<&'a dyn GeonamesTransport>,
}

impl<'a, B: EphemerisBackend + ?Sized> AstrologicalSubjectFactory<'a, B> {
    /// Borrow `backend` for all builders without selecting/changing its engine.
    ///
    /// No validation or calculation runs. Location lookups use sealed refusal
    /// until [`Self::with_transport`] supplies a transport.
    pub fn new(backend: &'a B) -> Self {
        Self {
            backend,
            transport: None,
        }
    }

    /// Use borrowed `transport` for builders created from the returned factory.
    ///
    /// Existing builders keep their captured transport. This method neither
    /// creates a client nor downloads data; credentials/cache rules are applied
    /// by the location resolver only if a build actually needs a lookup.
    pub fn with_transport(mut self, transport: &'a dyn GeonamesTransport) -> Self {
        self.transport = Some(transport);
        self
    }

    /// Begin a request for `name` at offset-free local civil datetime `local`.
    ///
    /// The timezone and DST interpretation are chosen during build, not taken
    /// from `local`. Subseconds are discarded; chrono's encoded leap second is
    /// forwarded as second 60 so build rejects it instead of using second 59.
    ///
    /// Chrono admits Gregorian civil dates, but build interprets years below 1
    /// as proleptic Julian and uses longitude-based local mean time (LMT), with
    /// astronomical numbering (0 = 1 BCE). Use [`Self::birth_options`] for
    /// Julian-only dates or missing civil components. This method reads no
    /// clock/timezone or backend; see [`AstrologicalSubjectFactory`] for defaults.
    pub fn birth_data(
        &self,
        name: impl Into<String>,
        local: NaiveDateTime,
    ) -> SubjectBuilder<'a, B> {
        self.birth_options(BirthData {
            name: name.into(),
            year: Some(local.year()),
            month: Some(local.month() as i32),
            day: Some(local.day() as i32),
            hour: Some(local.hour() as i32),
            minute: Some(local.minute() as i32),
            seconds: (local.second() + u32::from(local.nanosecond() >= 1_000_000_000)) as u8,
            online: true,
            ..BirthData::default()
        })
    }

    /// Move complete civil/options input `data` into a lazy request.
    ///
    /// All values, including `None` components and `online`, are retained, not
    /// merged with convenience defaults. Missing civil components are resolved
    /// during build from its captured clock in the selected zone. Validation
    /// and any location/timezone/backend work are likewise deferred.
    pub fn birth_options(&self, data: BirthData) -> SubjectBuilder<'a, B> {
        SubjectBuilder {
            backend: self.backend,
            transport: self.transport,
            data,
            route: Route::Birth,
            host_timezone_paths: None,
        }
    }

    /// Begin a request for `name` from UTC ISO text `iso_utc_time`.
    ///
    /// The initial target timezone is `Etc/GMT`; [`SubjectBuilder::timezone`]
    /// changes the local rendering, not the supplied instant. Build performs
    /// parsing, local conversion (including the historical longitude-LMT rule),
    /// whole-second projection and the two-second round-trip guard. Text is
    /// stored unchanged here; malformed/unsupported timestamps fail only on build.
    pub fn iso_utc_time(
        &self,
        name: impl Into<String>,
        iso_utc_time: impl Into<String>,
    ) -> SubjectBuilder<'a, B> {
        self.iso_utc_options(IsoUtcData {
            birth: BirthData {
                name: name.into(),
                online: true,
                tz_str: Some("Etc/GMT".into()),
                ..BirthData::default()
            },
            iso_utc_time: iso_utc_time.into(),
        })
    }

    /// Move `input` into the ISO route without merging convenience defaults.
    ///
    /// `input.iso_utc_time` supplies the instant; `input.birth` supplies location
    /// and chart options. Its civil components and DST flag are replaced by
    /// conversion at build. A `None` target zone is retained here and resolved
    /// by that route; an explicit empty key is not repaired by this constructor.
    /// Parsing, location/timezone work and calculation are deferred to build.
    pub fn iso_utc_options(&self, input: IsoUtcData) -> SubjectBuilder<'a, B> {
        SubjectBuilder {
            backend: self.backend,
            transport: self.transport,
            data: input.birth,
            route: Route::Iso(input.iso_utc_time),
            host_timezone_paths: None,
        }
    }

    /// Begin a lazy current-time request for `name`.
    ///
    /// Build resolves any required current-route location/timezone prefetch
    /// before sampling the selected instant. No clock is sampled here, so two
    /// builders need not represent the same instant when built later. Use
    /// [`Self::current_time_at`] for an explicitly captured UTC instant.
    pub fn current_time(&self, name: impl Into<String>) -> SubjectBuilder<'a, B> {
        self.current_options(CurrentData {
            birth: BirthData {
                name: name.into(),
                online: true,
                ..BirthData::default()
            },
            now_utc: None,
        })
    }

    /// Move `input` into the current route, preserving its location/chart options.
    ///
    /// `input.now_utc = Some(_)` supplies the selected instant; `None` defers it
    /// to build's clock. Civil components/DST options in `input.birth` are replaced
    /// by current-route conversion. No defaults, timezone lookup or clock read
    /// occur here. See [`Self::current_time_at`] for the named-zone qualification
    /// on deterministic injection.
    pub fn current_options(&self, input: CurrentData) -> SubjectBuilder<'a, B> {
        SubjectBuilder {
            backend: self.backend,
            transport: self.transport,
            data: input.birth,
            route: Route::Current(input.now_utc),
            host_timezone_paths: None,
        }
    }

    /// Begin a current-route request for `name` with selected UTC `instant`.
    ///
    /// No clock is read here. With a resolved named timezone, build converts
    /// `instant` to local whole-second labels and retains its exact zone offset,
    /// avoiding DST fold re-detection. Provide a timezone for deterministic
    /// injection: the configured host current route without a captured key uses
    /// its system-local wall clock instead. The default route can also sample
    /// its downstream birth clock even when the selected instant is injected.
    /// This does not override clocks on civil or ISO builders.
    pub fn current_time_at(
        &self,
        name: impl Into<String>,
        instant: DateTime<Utc>,
    ) -> SubjectBuilder<'a, B> {
        let mut builder = self.current_time(name);
        builder.route = Route::Current(Some(instant));
        builder
    }
}

/// Deferred constructor choice; setters share storage but not time interpretation.
enum Route {
    /// Local civil fields, with missing components resolved during build.
    Birth,
    /// Unparsed UTC ISO text; build replaces collected civil fields from it.
    Iso(String),
    /// Optional selected UTC instant; `None` samples the current-route clock.
    Current(Option<DateTime<Utc>>),
}

/// Lazy owned inputs for one subject, borrowing only backend and transport.
///
/// Setters consume and return the builder, replacing that field without
/// validation, clock reads, IO or backend configuration. Text is owned by the
/// builder; enums replace Python string vocabulary (parse external strings
/// explicitly). Optional setters accept a direct value or `None` to clear it.
/// Constructor defaults are described on [`AstrologicalSubjectFactory`]; an
/// options-based constructor may carry different values.
///
/// [`Self::build`] consumes the builder and runs its selected route. ISO/current
/// routes replace civil fields and DST selection from their instant; changing
/// [`Self::seconds`] or [`Self::is_dst`] cannot change that instant. Coordinates
/// use decimal degrees north/east and observer height uses meters. The zodiac,
/// perspective and selected backend determine result frame/center and supported
/// coverage; setters do not certify numerical availability.
#[must_use = "subject requests run only when build() is called"]
pub struct SubjectBuilder<'a, B: EphemerisBackend + ?Sized> {
    backend: &'a B,
    transport: Option<&'a dyn GeonamesTransport>,
    data: BirthData,
    route: Route,
    host_timezone_paths: Option<crate::foundation::host_timezone::HostTimezonePaths>,
}

impl<B: EphemerisBackend + ?Sized> SubjectBuilder<'_, B> {
    /// Set north-positive latitude `value` in degrees; build validates `[-90, 90]`.
    /// Polar latitudes are retained, not clamped by this setter.
    pub fn latitude(mut self, value: f64) -> Self {
        self.data.lat = Some(value);
        self
    }
    /// Set east-positive longitude `value` in degrees; build's location
    /// preparation wraps it to `[-180, 180)`, not this setter.
    pub fn longitude(mut self, value: f64) -> Self {
        self.data.lng = Some(value);
        self
    }
    /// Set IANA timezone key `value` without looking it up.
    /// Civil input is interpreted there; ISO/current instants are rendered there.
    /// The selected route owns empty-key validation and timezone-data errors.
    pub fn timezone(mut self, value: impl Into<String>) -> Self {
        self.data.tz_str = Some(value.into());
        self
    }
    /// Use explicit `paths` for checked host TZif resolution on any route.
    ///
    /// Directory order, optional final package path and ignored-relative-path
    /// diagnostics are retained unchanged. The caller captures the paths and
    /// forwards their diagnostics; this setter reads no environment/files and
    /// emits no output. Build uses the final location/options. Selected-file
    /// IO/conversion errors do not trigger another timezone database.
    ///
    /// Civil builders require complete year/month/day/hour/minute fields with
    /// this option; BCE or an explicit civil offset can bypass zone conversion.
    /// ISO resolves location before the zone; current can resolve online location
    /// before clock/zone conversion and replaces original civil fields. Without
    /// this option, constructors capture standalone host paths themselves rather
    /// than using a bundled timezone fallback.
    ///
    /// This example needs a configured backend, ephemeris resources and a host
    /// TZif for `Europe/Rome`; path capture is explicit and performed once.
    ///
    /// ```no_run
    /// use kerykeion_core::{AstrologicalSubjectFactory, backend::EphemerisBackend};
    /// use kerykeion_core::foundation::host_timezone::HostTimezonePaths;
    /// # fn cast(backend: &impl EphemerisBackend) -> Result<kerykeion_core::Subject, kerykeion_core::subjects::subject::HostIsoSubjectError> {
    /// let paths = HostTimezonePaths::from_environment(); // caller captures once
    /// AstrologicalSubjectFactory::new(backend)
    ///     .iso_utc_time("Fold", "2023-10-29T00:30:00Z")
    ///     .online(false).latitude(41.9).longitude(12.5).timezone("Europe/Rome")
    ///     .host_timezone_paths(paths).build_checked()
    /// # }
    /// ```
    pub fn host_timezone_paths(
        mut self,
        paths: crate::foundation::host_timezone::HostTimezonePaths,
    ) -> Self {
        self.host_timezone_paths = Some(paths);
        self
    }

    /// Set city label `value` for display and any required location lookup.
    /// Missing/empty-label defaults are resolved by the selected route at build.
    pub fn city(mut self, value: impl Into<String>) -> Self {
        self.data.city = Some(value.into());
        self
    }
    /// Set nation code `value` for display and location lookup (for example `IT`).
    /// This setter does not validate or resolve the code.
    pub fn nation(mut self, value: impl Into<String>) -> Self {
        self.data.nation = Some(value.into());
        self
    }
    /// Set whether missing location data may use the captured transport (`value`).
    /// Convenience constructors enable this; options constructors preserve their
    /// flag. False requires offline location inputs; true alone does not create
    /// a network client, and complete locations need no lookup.
    pub fn online(mut self, value: bool) -> Self {
        self.data.online = value;
        self
    }
    /// Set explicit GeoNames username `value`; environment/shared-default
    /// resolution occurs only when a build actually needs location lookup.
    pub fn geonames_username(mut self, value: impl Into<String>) -> Self {
        self.data.geonames_username = Some(value.into());
        self
    }
    /// Set lookup-cache time to live to `value` days.
    /// Unset input uses the location service's 30-day default; no cache is opened here.
    pub fn cache_expire_after_days(mut self, value: u32) -> Self {
        self.data.cache_expire_after_days = Some(value);
        self
    }
    /// Set `value` to suppress the shared-default GeoNames username warning.
    /// Does not suppress transport failures or other calculation warnings.
    pub fn suppress_geonames_warning(mut self, value: bool) -> Self {
        self.data.suppress_geonames_warning = value;
        self
    }
    /// Set civil seconds `value` (0–59, validated during build; default zero).
    /// ISO/current conversion replaces this field; leap seconds are not supported.
    pub fn seconds(mut self, value: u8) -> Self {
        self.data.seconds = value;
        self
    }
    /// Set civil wall-time disambiguation `value`: `Some(true)` selects the
    /// larger UTC offset, `Some(false)` the smaller, and `None` refuses a
    /// nonunique modern wall time. Historical longitude-LMT/explicit-offset
    /// conversion has its own policy; ISO/current routes replace this setting.
    pub fn is_dst(mut self, value: impl Into<Option<bool>>) -> Self {
        self.data.is_dst = value.into();
        self
    }
    /// Set observer height `value` in meters, or clear it with `None`.
    /// Topocentric positions, sect and horizon enrichment use the supplied height;
    /// native observer requests use zero when absent. No height lookup occurs here.
    pub fn altitude(mut self, value: impl Into<Option<f64>>) -> Self {
        self.data.altitude = value.into();
        self
    }
    /// Set zodiac `value` for longitudes/house cusps (default tropical).
    /// Build validates its combination with [`Self::sidereal_mode`]; this setter
    /// neither rotates existing values nor configures the backend.
    pub fn zodiac(mut self, value: ZodiacType) -> Self {
        self.data.zodiac_type = value;
        self
    }
    /// Set sidereal rotation mode `value`, or clear it with `None`.
    /// Build fills Fagan–Bradley for sidereal input without a mode and rejects a
    /// mode on tropical input. USER requires both custom-ayanamsa parameters.
    pub fn sidereal_mode(mut self, value: impl Into<Option<SiderealMode>>) -> Self {
        self.data.sidereal_mode = value.into();
        self
    }
    /// Set house system `value` (default Placidus); parse external strings first.
    ///
    /// ```
    /// use kerykeion_core::foundation::systems::HouseSystem;
    /// assert_eq!(HouseSystem::parse("P")?, HouseSystem::Placidus);
    /// # Ok::<(), kerykeion_core::KerykeionError>(())
    /// ```
    ///
    /// Arbitrary displayable values cannot masquerade as house systems:
    /// ```compile_fail
    /// use kerykeion_core::{SubjectBuilder, backend::EphemerisBackend};
    /// fn invalid<B: EphemerisBackend>(request: SubjectBuilder<'_, B>) {
    ///     request.house_system("P");
    /// }
    /// ```
    pub fn house_system(mut self, value: HouseSystem) -> Self {
        self.data.houses_system = value;
        self
    }
    /// Set observation center/correction policy `value` (default apparent
    /// geocentric). Build applies its point-filtering and enrichment gates;
    /// this setter changes no backend state.
    pub fn perspective(mut self, value: Perspective) -> Self {
        self.data.perspective_type = value;
        self
    }
    /// Set nakshatra-only rotation `value` (default Lahiri), or clear with `None`.
    /// Ignored for sidereal charts, whose zodiac supplies the rotation. When
    /// non-sidereal nakshatras are requested, `None` keeps uncorrected division
    /// with its warning. USER requires the paired custom epoch/offset values.
    pub fn nakshatra_ayanamsa(mut self, value: impl Into<Option<SiderealMode>>) -> Self {
        self.data.nakshatra_ayanamsa = value.into();
        self
    }
    /// Set USER ayanamsa reference epoch `value` as a Julian day, or clear it.
    /// Use the reference-epoch time scale of the selected backend's sidereal
    /// service, represented by [`crate::backend::SiderealModeWithParams::custom_t0`].
    /// The neutral parameter is a Julian day without a universal UT/TT tag;
    /// this setter does not reinterpret it as the chart's UT instant or convert
    /// between time scales. Build requires the paired
    /// [`Self::custom_ayanamsa_ayan_t0`] value whenever either is supplied.
    pub fn custom_ayanamsa_t0(mut self, value: impl Into<Option<f64>>) -> Self {
        self.data.custom_ayanamsa_t0 = value.into();
        self
    }
    /// Set USER ayanamsa offset `value` in degrees at the custom reference epoch,
    /// or clear it with `None`. Build checks the pair with
    /// [`Self::custom_ayanamsa_t0`]; this setter performs no rotation.
    pub fn custom_ayanamsa_ayan_t0(mut self, value: impl Into<Option<f64>>) -> Self {
        self.data.custom_ayanamsa_ayan_t0 = value.into();
        self
    }
    /// Collect owned point selection `value` in iteration order.
    /// An explicit empty iterator fails during build; omitting this setter keeps
    /// the constructor's selection (normally defaults). Perspective-incompatible
    /// points are filtered with warnings; legacy star aliases are redirected.
    /// The result reports successful calculation order, not necessarily input order.
    pub fn active_points(mut self, value: impl IntoIterator<Item = AstrologicalPoint>) -> Self {
        self.data.active_points = Some(value.into_iter().collect());
        self
    }
    /// Collect fixed-star catalog names `value`; borrowed names are copied.
    /// Build trims/deduplicates names, replaces underscores with spaces for
    /// catalog queries and retains successful stars in request order. An empty
    /// iterator requests no stars; missing optional stars can warn/be omitted.
    pub fn active_fixed_stars<S: Into<String>>(
        mut self,
        value: impl IntoIterator<Item = S>,
    ) -> Self {
        self.data.active_fixed_stars = Some(value.into_iter().map(Into::into).collect());
        self
    }
    /// Set lunar-phase enrichment `value` (default true). Build adds the summary
    /// only in an Earth-centered frame with both Sun and Moon available.
    pub fn lunar_phase(mut self, value: bool) -> Self {
        self.data.calculate_lunar_phase = value;
        self
    }
    /// Set Ptolemaic essential-dignity enrichment `value` (default false).
    /// Build applies the tables to stored classical planets, excluding fixed
    /// stars; this optional stage adds no Earth-centered perspective gate.
    pub fn dignities(mut self, value: bool) -> Self {
        self.data.calculate_dignities = value;
        self
    }
    /// Set nakshatra/pada/lord enrichment `value` (default false) for stored
    /// points/stars, using [`Self::nakshatra_ayanamsa`] on non-sidereal charts.
    pub fn nakshatra(mut self, value: bool) -> Self {
        self.data.calculate_nakshatra = value;
        self
    }
    /// Set Gauquelin-sector enrichment `value` (default false): per-point sectors
    /// and a 36-sector cusp ring. Non-Earth-centered perspectives skip it;
    /// acquisition failures retain the existing warning/approximation policy.
    pub fn gauquelin(mut self, value: bool) -> Self {
        self.data.calculate_gauquelin = value;
        self
    }
    /// Set local-space horizon enrichment `value` (default false), in degrees.
    /// Earth-centered frames only; azimuth is south through west and altitude
    /// is true/unrefracted. Unavailable sidereal rotation or per-point transform
    /// failures can leave optional values absent with logging.
    pub fn local_space(mut self, value: bool) -> Self {
        self.data.calculate_local_space = value;
        self
    }
    /// Set nutation/obliquity enrichment `value` (default false).
    /// Unlike horizon enrichment it has no perspective gate; an optional backend
    /// failure logs a warning and leaves the subject's nutation value absent.
    pub fn nutation(mut self, value: bool) -> Self {
        self.data.calculate_nutation = value;
        self
    }
    /// Consume this request and create an owned [`Subject`] on the selected route.
    ///
    /// This is the first eager step: the route may sample clocks, resolve
    /// timezone/location data, consult its lookup cache and call the borrowed
    /// backend. Complete offline location avoids network; no missing transport
    /// is silently created. The factory never switches engines on failure.
    /// Optional omissions/fallbacks keep their diagnostic policy and structured
    /// records on the subject; required calculation failures remain failures.
    ///
    /// # Errors
    ///
    /// Propagates civil/configuration/point-selection, location/transport,
    /// timezone/conversion, required-house/position and ISO round-trip failures.
    /// Checked host errors use
    /// [`subject::HostIsoSubjectError::into_kerykeion_error`] for the public error
    /// category; use [`Self::build_checked`] to retain their detailed causes.
    pub fn build(self) -> Result<Subject> {
        self.build_checked()
            .map_err(subject::HostIsoSubjectError::into_kerykeion_error)
    }

    /// Build while retaining configured-host timezone IO/conversion causes.
    ///
    /// With [`Self::host_timezone_paths`], dispatches to checked civil, ISO or
    /// current preparation, then the shared executor. Civil requires complete
    /// fields and performs no default clock read; ISO resolves location before
    /// zone conversion; current captures location before its selected clock and
    /// zone conversion, then runs birth validation. Resolved whole-second offsets
    /// avoid a second wall-time localization.
    ///
    /// Without explicit paths, the ordinary constructors capture standalone host
    /// paths and retain their clock stages; their already projected errors are
    /// wrapped as `HostIsoSubjectError::Subject`. This wrapper does not restore
    /// checked causes already consumed by those constructors. Both configurations
    /// return the same owned subject type and use the supplied backend only.
    ///
    /// # Errors
    ///
    /// The validation, transport, backend and ISO two-second round-trip failures
    /// of [`Self::build`], plus retained `HostIsoSubjectError::Timezone` causes
    /// for configured host lookup/data/conversion. Missing civil fields refuse
    /// instead of reading a clock on the configured civil route. Online current
    /// location uses the supplied transport; no route silently selects bundled
    /// timezone data after a host failure.
    pub fn build_checked(self) -> std::result::Result<Subject, subject::HostIsoSubjectError> {
        let transport = self.transport.unwrap_or(&SealedTransport);
        if let Some(paths) = self.host_timezone_paths {
            return match self.route {
                Route::Iso(iso_utc_time) => {
                    subject::create_subject_from_iso_utc_host_with_transport(
                        self.backend,
                        &IsoUtcData {
                            birth: self.data,
                            iso_utc_time,
                        },
                        transport,
                        &paths,
                    )
                }
                Route::Birth => subject::create_subject_from_complete_civil_host_with_transport(
                    self.backend,
                    &self.data,
                    transport,
                    &paths,
                ),
                Route::Current(now_utc) => {
                    subject::create_subject_from_current_time_host_with_transport(
                        self.backend,
                        &CurrentData {
                            birth: self.data,
                            now_utc,
                        },
                        transport,
                        &paths,
                    )
                }
            };
        }
        let result = match self.route {
            Route::Birth => {
                subject::create_subject_with_transport(self.backend, &self.data, transport)
            }
            Route::Iso(iso_utc_time) => subject::create_subject_from_iso_utc_with_transport(
                self.backend,
                &IsoUtcData {
                    birth: self.data,
                    iso_utc_time,
                },
                transport,
            ),
            Route::Current(now_utc) => subject::create_subject_from_current_time_with_transport(
                self.backend,
                &CurrentData {
                    birth: self.data,
                    now_utc,
                },
                transport,
            ),
        };
        result.map_err(subject::HostIsoSubjectError::Subject)
    }
}
