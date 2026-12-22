//! Borrow existing SetupIo services through the common setup stage graph.
//! Paths/reports stay checked native owners; no live-object interpreter or
//! default HTTP client is invented by this adapter.
use super::workflow::{
    self, Category, DownloadStages, EntryStages, FileStages, Status, SummaryStages,
};
use super::{LicenseDecision, SetupFailure, SetupIo, SetupOptions, SetupReport, SetupSummary};
use std::{
    convert::Infallible,
    path::{Path, PathBuf},
};

/// Borrowed input callback; the same mutable IO owner and failure cross each prompt.
type Prompt<'a, I> = &'a mut dyn FnMut(&mut I) -> Result<Option<String>, SetupFailure>;

struct Native<'a, I: SetupIo> {
    io: &'a mut I,
    default: Option<&'a Path>,
    answer: Option<String>,
    prompt: Option<Prompt<'a, I>>,
}
impl<I: SetupIo> FileStages for Native<'_, I> {
    type Path = PathBuf;
    type Url = String;
    type Prepared = (String, PathBuf);
    type Error = SetupFailure;
    fn nonempty(&mut self, p: &PathBuf) -> Result<bool, SetupFailure> {
        self.io.file_nonempty_checked(p)
    }
    fn skip(&mut self, p: &PathBuf) -> Result<(), SetupFailure> {
        self.io.emit_checked(&format!(
            "  skip (exists): {}",
            p.file_name().unwrap_or_default().to_string_lossy()
        ))
    }
    fn prepare(&mut self, url: &String, p: &PathBuf) -> Result<Self::Prepared, SetupFailure> {
        Ok((url.clone(), p.clone()))
    }
    fn attempt(&mut self, s: &Self::Prepared) -> Result<(), SetupFailure> {
        self.io.emit_progress_checked(&format!(
            "  downloading:   {} ... ",
            s.1.file_name().unwrap_or_default().to_string_lossy()
        ))?;
        let transferred = self.io.transfer_checked(&s.0, &s.1)?;
        let size = self.io.downloaded_size(&s.1, transferred)?;
        self.io
            .emit_checked(&format!("OK ({} KB)", super::format_kilobytes(size)))
    }
    fn failed(&mut self, state: &Self::Prepared, error: SetupFailure) -> Result<(), SetupFailure> {
        match error {
            SetupFailure::Service(_) => Err(error),
            SetupFailure::Download(message) => {
                self.io.emit_checked(&format!("FAILED ({message})"))?;
                self.io.cleanup_failed(&state.1)
            }
        }
    }
}
impl<I: SetupIo> DownloadStages for Native<'_, I> {
    type Path = PathBuf;
    type Name = String;
    type Url = String;
    type Text = String;
    type Flag = bool;
    type Status = Status;
    type Report = SetupReport;
    type MainIter = std::vec::IntoIter<String>;
    type AsteroidIter = std::vec::IntoIter<(String, String)>;
    type Error = SetupFailure;
    fn mkdir(&mut self, p: &PathBuf) -> Result<(), SetupFailure> {
        self.io.create_dir_all(p).map_err(SetupFailure::Service)
    }
    fn report(&mut self) -> Result<SetupReport, SetupFailure> {
        Ok(SetupReport::default())
    }
    fn begin(&mut self, p: &PathBuf) -> Result<(), SetupFailure> {
        self.io.emit_checked("")?;
        self.io
            .emit_checked(&format!("Target directory: {}", super::display_path(p)))?;
        self.io.emit_checked("")?;
        self.io.emit_checked("Main ephemeris files (from GitHub):")
    }
    fn mains(&mut self) -> Result<Self::MainIter, SetupFailure> {
        Ok(super::MAIN_FILES
            .iter()
            .map(|s| s.to_string())
            .collect::<Vec<_>>()
            .into_iter())
    }
    fn next_main(&mut self, i: &mut Self::MainIter) -> Result<Option<String>, SetupFailure> {
        Ok(i.next())
    }
    fn main_dest(&mut self, p: &PathBuf, n: &String) -> Result<PathBuf, SetupFailure> {
        Ok(super::main_file_dest(p, n))
    }
    fn url(&mut self, n: &String) -> Result<String, SetupFailure> {
        Ok(super::main_file_url(n))
    }
    fn download(&mut self, u: &String, p: &PathBuf) -> Result<Status, SetupFailure> {
        workflow::file(self, u, p)
    }
    fn status(&mut self, s: &Status, n: &str) -> Result<bool, SetupFailure> {
        Ok(s.name() == n)
    }
    fn record(
        &mut self,
        r: &mut SetupReport,
        c: Category,
        p: &PathBuf,
        n: &String,
    ) -> Result<(), SetupFailure> {
        match c {
            Category::Main => r.main.push(super::display_path(p)),
            Category::Existing => r.existing.push(super::display_path(p)),
            Category::Failed => r.failed.push(n.clone()),
        }
        Ok(())
    }
    fn skip_asteroids(&mut self, b: &bool) -> Result<bool, SetupFailure> {
        Ok(*b)
    }
    fn line(&mut self, s: &str) -> Result<(), SetupFailure> {
        self.io.emit_checked(s)
    }
    fn asteroids(&mut self) -> Result<Self::AsteroidIter, SetupFailure> {
        Ok(super::ASTEROID_FILES
            .iter()
            .map(|(d, n)| (d.to_string(), n.to_string()))
            .collect::<Vec<_>>()
            .into_iter())
    }
    fn next_asteroid(
        &mut self,
        i: &mut Self::AsteroidIter,
    ) -> Result<Option<(String, String)>, SetupFailure> {
        Ok(i.next())
    }
    fn asteroid_dest(
        &mut self,
        p: &PathBuf,
        d: &String,
        n: &String,
    ) -> Result<PathBuf, SetupFailure> {
        Ok(super::asteroid_file_dest(p, d, n))
    }
    fn nonempty(&mut self, p: &PathBuf) -> Result<bool, SetupFailure> {
        self.io.file_nonempty_checked(p)
    }
    fn label(&mut self, d: &String, n: &String) -> Result<String, SetupFailure> {
        Ok(format!("{d}/{n}"))
    }
    fn found(&mut self, s: &String) -> Result<(), SetupFailure> {
        self.io.emit_checked(&format!("  found:         {s}"))
    }
    fn contains(&mut self, v: &[String], s: &String) -> Result<bool, SetupFailure> {
        Ok(v.contains(s))
    }
    fn instructions(&mut self, p: &PathBuf) -> Result<(), SetupFailure> {
        self.io.emit_checked(&super::asteroid_instructions(p))
    }
}
enum Failure {
    Io(SetupFailure),
    Exit(LicenseDecision),
}
impl<I: SetupIo> EntryStages for Native<'_, I> {
    type Args = SetupOptions;
    type Answer = String;
    type Report = SetupReport;
    type Summary = SetupSummary;
    type Error = Failure;
    fn notice(&mut self) -> Result<(), Failure> {
        self.io
            .emit_checked(super::LICENSE_WARNING)
            .map_err(Failure::Io)
    }
    fn assumes_yes(&mut self, a: &SetupOptions) -> Result<bool, Failure> {
        Ok(a.assume_yes)
    }
    fn answer(&mut self) -> Result<Option<String>, Failure> {
        match &mut self.prompt {
            Some(prompt) => prompt(self.io).map_err(Failure::Io),
            None => Ok(self.answer.clone()),
        }
    }
    fn abort(&mut self) -> Result<(), Failure> {
        self.io.emit_checked("\nAborted.").map_err(Failure::Io)?;
        Err(Failure::Exit(LicenseDecision::Aborted))
    }
    fn unbound_answer(&mut self) -> Failure {
        Failure::Io(SetupFailure::Service(
            "unassigned setup licence answer".into(),
        ))
    }
    fn accepts(&mut self, s: &String) -> Result<bool, Failure> {
        Ok(super::confirm_license(s))
    }
    fn cancel(&mut self) -> Result<(), Failure> {
        self.io
            .emit_checked("Download cancelled.")
            .map_err(Failure::Io)?;
        Err(Failure::Exit(LicenseDecision::Cancelled))
    }
    fn download(&mut self, a: &SetupOptions) -> Result<SetupReport, Failure> {
        workflow::download(self, &a.target, &a.skip_asteroids).map_err(Failure::Io)
    }
    fn summary(&mut self, a: &SetupOptions, r: SetupReport) -> Result<SetupSummary, Failure> {
        Ok(SetupSummary {
            downloaded: r.downloaded_count(),
            existing: r.existing.len(),
            failed: r.failed.len(),
            is_default_target: match self.default {
                Some(default) => default == a.target.as_path(),
                None => {
                    super::default_target_dir_checked()
                        .map_err(|error| Failure::Io(SetupFailure::Service(error.to_string())))?
                        == a.target
                }
            },
            target: super::display_path(&a.target),
        })
    }
}
struct Render<'a, F> {
    summary: &'a SetupSummary,
    line: F,
}
impl<F, E> SummaryStages for Render<'_, F>
where
    F: FnMut(&str) -> Result<(), E>,
{
    type Error = E;
    fn line(&mut self, s: &str) -> Result<(), E> {
        (self.line)(s)
    }
    fn count(&mut self, c: Category, prefix: &str) -> Result<(), E> {
        let n = match c {
            Category::Main => self.summary.downloaded,
            Category::Existing => self.summary.existing,
            Category::Failed => self.summary.failed,
        };
        self.line(&format!("{prefix}{n} files"))
    }
    fn has_failures(&mut self) -> Result<bool, E> {
        Ok(self.summary.failed > 0)
    }
    fn target(&mut self, prefix: &str) -> Result<(), E> {
        self.line(&format!("{prefix}{}", self.summary.target))
    }
    fn is_default(&mut self) -> Result<bool, E> {
        Ok(self.summary.is_default_target)
    }
}
/// Run the shared manifest graph through the existing injectable transport.
pub(super) fn download(
    target: &Path,
    skip: bool,
    io: &mut impl SetupIo,
) -> Result<SetupReport, String> {
    workflow::download(
        &mut Native {
            io,
            default: None,
            answer: None,
            prompt: None,
        },
        &target.to_owned(),
        &skip,
    )
    .map_err(|error| error.to_string())
}
/// Preserve the original typed entry result and licence decision boundaries.
pub(super) fn main(
    options: &SetupOptions,
    answer: Option<&str>,
    io: &mut impl SetupIo,
) -> Result<Result<SetupSummary, LicenseDecision>, String> {
    match workflow::entry(
        &mut Native {
            io,
            default: None,
            answer: answer.map(str::to_owned),
            prompt: None,
        },
        options,
    ) {
        Ok(s) => Ok(Ok(s)),
        Err(Failure::Exit(d)) => Ok(Err(d)),
        Err(Failure::Io(e)) => Err(e.to_string()),
    }
}
/// Run the same entry owner with a prompt captured for this invocation only.
pub(super) fn main_with_prompt<I: SetupIo>(
    options: &SetupOptions,
    io: &mut I,
    mut prompt: impl FnMut(&mut I) -> Result<Option<String>, SetupFailure>,
) -> Result<Result<SetupSummary, LicenseDecision>, String> {
    match workflow::entry(
        &mut Native {
            io,
            default: None,
            answer: None,
            prompt: Some(&mut prompt),
        },
        options,
    ) {
        Ok(summary) => Ok(Ok(summary)),
        Err(Failure::Exit(decision)) => Ok(Err(decision)),
        Err(Failure::Io(error)) => Err(error.to_string()),
    }
}
/// Emit the existing summary graph through the caller's actual line service.
pub(super) fn write_lines<E>(
    summary: &SetupSummary,
    line: impl FnMut(&str) -> Result<(), E>,
) -> Result<(), E> {
    workflow::summary(&mut Render { summary, line })
}
/// Render the existing checked summary using the same source-ordered graph.
pub(super) fn render(summary: &SetupSummary) -> String {
    let mut text = String::new();
    let result = write_lines(summary, |line| {
        text.push_str(line);
        text.push('\n');
        Ok::<(), Infallible>(())
    });
    match result {
        Ok(()) => text,
        Err(error) => match error {},
    }
}

/// Apply the same workflow with an explicit boundary-captured default directory.
pub(super) fn main_with_default_and_prompt<I: SetupIo>(
    options: &SetupOptions,
    default: &Path,
    io: &mut I,
    mut prompt: impl FnMut(&mut I) -> Result<Option<String>, SetupFailure>,
) -> Result<Result<SetupSummary, LicenseDecision>, String> {
    match workflow::entry(
        &mut Native {
            io,
            default: Some(default),
            answer: None,
            prompt: Some(&mut prompt),
        },
        options,
    ) {
        Ok(summary) => Ok(Ok(summary)),
        Err(Failure::Exit(decision)) => Ok(Err(decision)),
        Err(Failure::Io(error)) => Err(error.to_string()),
    }
}
