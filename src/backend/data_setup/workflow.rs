//! Shared setup-file, manifest, licence and summary stages.
//! Transports retain their actual paths, errors and outputs. The policy owns
//! status classification and ordering; it neither opens data nor fetches URLs.

/// Outcome of one requested main-file transfer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// The prepared transfer completed successfully.
    Downloaded,
    /// The requested destination was already present and nonempty.
    Exists,
    /// An admitted attempt failure was reported and cleaned up.
    Failed,
}
impl Status {
    /// Public source status spelling; no alternate success state is inferred.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Downloaded => "downloaded",
            Self::Exists => "exists",
            Self::Failed => "failed",
        }
    }
}
/// Actual file transport: preparation is outside the handled attempt scope.
pub trait FileStages {
    /// Actual destination representation; no path normalization is imposed.
    type Path;
    /// Original URL representation passed to the chosen transport.
    type Url;
    /// Transport-owned transfer state, prepared before the handled scope.
    type Prepared;
    /// Original transport failure or explicit entry exit; never a fabricated result.
    type Error;
    /// Observe existing nonempty-file state; metadata errors retain transport scope.
    fn nonempty(&mut self, dest: &Self::Path) -> Result<bool, Self::Error>;
    /// Emit the existing-file notice after the successful nonempty observation.
    fn skip(&mut self, dest: &Self::Path) -> Result<(), Self::Error>;
    /// Prepare the atomic destination without entering the handled attempt scope.
    fn prepare(
        &mut self,
        url: &Self::Url,
        dest: &Self::Path,
    ) -> Result<Self::Prepared, Self::Error>;
    /// Transfer the prepared file and emit its size in kilobytes; errors keep their original type.
    fn attempt(&mut self, state: &Self::Prepared) -> Result<(), Self::Error>;
    /// Handle an admitted attempt error and temporary cleanup; unrelated or cleanup failures escape.
    fn failed(&mut self, state: &Self::Prepared, error: Self::Error) -> Result<(), Self::Error>;
}
/// Execute one skip/attempt/failure graph over the original atomic transport.
/// Preparation and nonempty errors escape; only transport-admitted attempt
/// failures become Failed. Cleanup/print errors remain errors of their stage.
pub fn file<P: FileStages>(p: &mut P, url: &P::Url, dest: &P::Path) -> Result<Status, P::Error> {
    if p.nonempty(dest)? {
        p.skip(dest)?;
        return Ok(Status::Exists);
    }
    let state = p.prepare(url, dest)?;
    match p.attempt(&state) {
        Ok(()) => Ok(Status::Downloaded),
        Err(error) => {
            p.failed(&state, error)?;
            Ok(Status::Failed)
        }
    }
}

/// Report destination selected by the shared status graph.
#[derive(Clone, Copy)]
pub enum Category {
    /// Main files downloaded by the current request.
    Main,
    /// Files observed already present during either manifest traversal.
    Existing,
    /// Main file names whose admitted transfer failed.
    Failed,
}
/// One fallible manifest step, retaining both original directory/name operands.
type AsteroidStep<N, E> = Result<Option<(N, N)>, E>;

/// Real manifest/path/report services; both transports implement every used slot.
pub trait DownloadStages {
    /// Actual destination representation; no path normalization is imposed.
    type Path;
    /// Actual ordered manifest name; no string coercion is imposed.
    type Name: Clone;
    /// Original URL representation passed to the chosen transport.
    type Url;
    /// Actual formatted label, retaining its original reference identity.
    type Text: Clone;
    /// Original asteroid-skip value, tested only after main transfers.
    type Flag;
    /// Actual transfer status; only the policy compares its public spellings.
    type Status;
    /// Actual four-category result, without a serialized snapshot.
    type Report;
    /// Retained main-manifest iterator; advances only at the next stage.
    type MainIter;
    /// Retained directory/name iterator; each traversal is acquired afresh.
    type AsteroidIter;
    /// Original transport failure or explicit entry exit; never a fabricated result.
    type Error;
    /// Create the requested target and parents before allocating a report; errors propagate.
    fn mkdir(&mut self, target: &Self::Path) -> Result<(), Self::Error>;
    /// Create the four empty report lists in their declared key order.
    fn report(&mut self) -> Result<Self::Report, Self::Error>;
    /// Emit the target and main-file header before acquiring the manifest iterator.
    fn begin(&mut self, target: &Self::Path) -> Result<(), Self::Error>;
    /// Acquire the current ordered main-file manifest without consuming it ahead.
    fn mains(&mut self) -> Result<Self::MainIter, Self::Error>;
    /// Advance one current main-file entry; iteration errors propagate unchanged.
    fn next_main(&mut self, iter: &mut Self::MainIter) -> Result<Option<Self::Name>, Self::Error>;
    /// Join the original target/name once through the transport path operation.
    fn main_dest(
        &mut self,
        target: &Self::Path,
        name: &Self::Name,
    ) -> Result<Self::Path, Self::Error>;
    /// Format the current base and original name into the requested URL.
    fn url(&mut self, name: &Self::Name) -> Result<Self::Url, Self::Error>;
    /// Invoke the actual download service with original path/URL or admitted arguments.
    fn download(&mut self, url: &Self::Url, dest: &Self::Path)
    -> Result<Self::Status, Self::Error>;
    /// Compare one actual status to its requested spelling, retaining comparison errors.
    fn status(&mut self, status: &Self::Status, name: &str) -> Result<bool, Self::Error>;
    /// Append the selected path/name to the actual report after status classification.
    fn record(
        &mut self,
        report: &mut Self::Report,
        category: Category,
        path: &Self::Path,
        name: &Self::Name,
    ) -> Result<(), Self::Error>;
    /// Test the original skip value after every main-file stage has completed.
    fn skip_asteroids(&mut self, flag: &Self::Flag) -> Result<bool, Self::Error>;
    /// Emit one source print argument through the selected transcript service.
    fn line(&mut self, text: &str) -> Result<(), Self::Error>;
    /// Acquire a fresh current asteroid manifest for this traversal.
    fn asteroids(&mut self) -> Result<Self::AsteroidIter, Self::Error>;
    /// Advance and unpack exactly one directory/name entry, preserving iterator errors.
    fn next_asteroid(
        &mut self,
        iter: &mut Self::AsteroidIter,
    ) -> AsteroidStep<Self::Name, Self::Error>;
    /// Join target, directory and name in that order, without normalization.
    fn asteroid_dest(
        &mut self,
        target: &Self::Path,
        dir: &Self::Name,
        name: &Self::Name,
    ) -> Result<Self::Path, Self::Error>;
    /// Observe existing nonempty-file state; metadata errors retain transport scope.
    fn nonempty(&mut self, path: &Self::Path) -> Result<bool, Self::Error>;
    /// Format the directory/name relative label at its original observation point.
    fn label(&mut self, dir: &Self::Name, name: &Self::Name) -> Result<Self::Text, Self::Error>;
    /// Emit one detected relative label after the complete detection traversal.
    fn found(&mut self, text: &Self::Text) -> Result<(), Self::Error>;
    /// Test found-label membership with the transport identity/equality protocol.
    fn contains(&mut self, found: &[Self::Text], text: &Self::Text) -> Result<bool, Self::Error>;
    /// Format and print the current manual-mirror instructions only when required.
    fn instructions(&mut self, target: &Self::Path) -> Result<(), Self::Error>;
}
/// Run the single manifest/bookkeeping graph without fixing a live manifest.
/// Main files are visited once; asteroid detection, found output and the second
/// missing-file traversal retain their source order. No asteroid is downloaded.
pub fn download<P: DownloadStages>(
    p: &mut P,
    target: &P::Path,
    skip: &P::Flag,
) -> Result<P::Report, P::Error> {
    p.mkdir(target)?;
    let mut report = p.report()?;
    p.begin(target)?;
    let mut mains = p.mains()?;
    while let Some(name) = p.next_main(&mut mains)? {
        let dest = p.main_dest(target, &name)?;
        let url = p.url(&name)?;
        let status = p.download(&url, &dest)?;
        let category = if p.status(&status, "downloaded")? {
            Category::Main
        } else if p.status(&status, "exists")? {
            Category::Existing
        } else {
            Category::Failed
        };
        p.record(&mut report, category, &dest, &name)?;
    }
    drop(mains);
    if p.skip_asteroids(skip)? {
        p.line("\nAsteroid files: skipped (--skip-asteroids)")?;
        return Ok(report);
    }
    p.line("\nTNO/dwarf planet ephemeris files:")?;
    let mut found = Vec::new();
    let mut asteroids = p.asteroids()?;
    while let Some((dir, name)) = p.next_asteroid(&mut asteroids)? {
        let dest = p.asteroid_dest(target, &dir, &name)?;
        if p.nonempty(&dest)? {
            found.push(p.label(&dir, &name)?);
            p.record(&mut report, Category::Existing, &dest, &name)?;
        }
    }
    drop(asteroids);
    for text in &found {
        p.found(text)?;
    }
    let mut missing = false;
    let mut asteroids = p.asteroids()?;
    while let Some((dir, name)) = p.next_asteroid(&mut asteroids)? {
        let label = p.label(&dir, &name)?;
        if !p.contains(&found, &label)? {
            missing = true;
        }
    }
    drop(asteroids);
    if missing {
        p.instructions(target)?;
    }
    Ok(report)
}

/// Existing admitted entry arguments and licence/input/download services.
pub trait EntryStages {
    /// Admitted entry arguments retained through all later target reads.
    type Args;
    /// The actual normalized licence response; no early boolean conversion.
    type Answer;
    /// Actual four-category result, without a serialized snapshot.
    type Report;
    /// Retained counts and target services, acquired before presentation.
    type Summary;
    /// Original transport failure or explicit entry exit; never a fabricated result.
    type Error;
    /// Print the licence notice before reading the acceptance flag.
    fn notice(&mut self) -> Result<(), Self::Error>;
    /// Read and test the current acceptance flag without prompting early.
    fn assumes_yes(&mut self, args: &Self::Args) -> Result<bool, Self::Error>;
    /// Read/normalize a response; None denotes only the admitted EOF/interrupt case.
    fn answer(&mut self) -> Result<Option<Self::Answer>, Self::Error>;
    /// Print the interrupted-input notice and invoke the actual exit-one service.
    fn abort(&mut self) -> Result<(), Self::Error>;
    /// Produce the original missing-answer failure if a caller exit hook returned.
    fn unbound_answer(&mut self) -> Self::Error;
    /// Test the normalized answer against the two accepted source spellings.
    fn accepts(&mut self, answer: &Self::Answer) -> Result<bool, Self::Error>;
    /// Print cancellation and invoke the actual exit-zero service, preserving fallthrough.
    fn cancel(&mut self) -> Result<(), Self::Error>;
    /// Invoke the actual download service with original path/URL or admitted arguments.
    fn download(&mut self, args: &Self::Args) -> Result<Self::Report, Self::Error>;
    /// Retain downloaded/existing/failed counts in order before any summary print.
    fn summary(
        &mut self,
        args: &Self::Args,
        report: Self::Report,
    ) -> Result<Self::Summary, Self::Error>;
}
/// Resolve the licence and acquire the report before summary presentation.
/// A returning caller exit hook preserves fallthrough; interrupted input has no
/// assigned answer. Typed callers map actual exit outcomes to LicenseDecision.
pub fn entry<P: EntryStages>(p: &mut P, args: &P::Args) -> Result<P::Summary, P::Error> {
    p.notice()?;
    if !p.assumes_yes(args)? {
        let Some(answer) = p.answer()? else {
            p.abort()?;
            return Err(p.unbound_answer());
        };
        if !p.accepts(&answer)? {
            p.cancel()?;
        }
    }
    let report = p.download(args)?;
    p.summary(args, report)
}
/// Summary presentation over retained counts and the original target reads.
pub trait SummaryStages {
    /// Original transport failure or explicit entry exit; never a fabricated result.
    type Error;
    /// Emit one source print argument through the selected transcript service.
    fn line(&mut self, text: &str) -> Result<(), Self::Error>;
    /// Emit the selected retained count with its source prefix and files suffix.
    fn count(&mut self, category: Category, prefix: &str) -> Result<(), Self::Error>;
    /// Test the retained failed count only before the optional failure line.
    fn has_failures(&mut self) -> Result<bool, Self::Error>;
    /// Read/format the current target after the supplied source prefix.
    fn target(&mut self, prefix: &str) -> Result<(), Self::Error>;
    /// Perform the late original target/default comparison; errors remain observable.
    fn is_default(&mut self) -> Result<bool, Self::Error>;
}
/// Emit exactly the source summary sequence through the chosen output service.
/// Typed render returns the accumulated transcript; live main calls current
/// print at each original stage. Target/default callbacks stay late and live.
pub fn summary<P: SummaryStages>(p: &mut P) -> Result<(), P::Error> {
    p.line("\n============================================================")?;
    p.count(Category::Main, "Downloaded:     ")?;
    p.count(Category::Existing, "Found existing: ")?;
    if p.has_failures()? {
        p.count(Category::Failed, "Failed:         ")?;
    }
    p.target("Location:       ")?;
    p.line("\nTo use the swisseph backend, set this environment variable:\n")?;
    p.line("  export KERYKEION_BACKEND=swisseph")?;
    if p.is_default()? {
        p.line("\nThe data directory is auto-detected (default location); set")?;
        p.target("  export KERYKEION_EPHE_PATH=")?;
        p.line("only to override it.")?;
    } else {
        p.target("  export KERYKEION_EPHE_PATH=")?;
    }
    p.line("")
}
