//! Chart drawer files implementation.

use super::ChartDrawer;
use super::drawer::{default_output_dir, sanitize_output_basename, source_filename_suffix};
use super::{ChartStyle, KerykeionError, Path, PathBuf, Result, SvgRenderOptions};

impl<'a> ChartDrawer<'a> {
    // ------------------------------------------------------------------
    // File-output lifecycle
    // ------------------------------------------------------------------

    /// Default file stem (without extension) for `suffix` on this chart.
    ///
    /// Port of `ChartDrawer._get_default_filename_suffix`: a
    /// `DualReturnChart` names the return in English
    /// (`"<name> - DualReturnChart Chart - <Solar Return><suffix>"`) so a
    /// heliocentric and a node-crossing return for the same subject never
    /// overwrite each other; a classic wheel-only or grid-only export of a
    /// Natal chart with `external_view` is filed as `ExternalNatal` (the
    /// modern wheel ignores `external_view`, so its files keep the `Natal`
    /// name instead of claiming a layout the drawing does not have);
    /// everything else is `"<name> - <ChartType> Chart<suffix>"`. The
    /// English label — never the translated one — keeps filenames stable
    /// across `chart_language` values.
    pub fn default_filename(&self, suffix: &str) -> String {
        source_filename_suffix(self.data, self.options.external_view, suffix)
    }

    /// Render with default options and save in the user's home directory.
    /// Uses the source's sanitized subject/chart/style filename; never recasts.
    /// Returns the written path, preserving IO errors and render diagnostics.
    /// See [`Self::save_svg_with_options`] for destination, filename and overrides.
    pub fn save_svg(&self) -> Result<PathBuf> {
        self.save_svg_with_options(None, None, &SvgRenderOptions::default())
    }

    /// Render the full chart and write it to disk, returning the file path.
    ///
    /// Port of `ChartDrawer.save_svg`: the effective style (per-render
    /// override or drawer default) selects the `" - Modern"` /
    /// `" - Classic"` default-filename suffix, then the document from
    /// [`ChartDrawer::render_with_options`] is written to
    /// disk (`_write_svg_to_disk` in the source). The source returns
    /// `None`; the Rust port returns the written path instead.
    ///
    /// # Errors
    ///
    /// Returns [`KerykeionError::IoError`] when the home directory cannot
    /// be determined or the file cannot be written. Checked degree/aspect-list
    /// arithmetic propagates before path lookup/write using its original message
    /// and invalid-input or unexpected-error category.
    pub fn save_svg_with_options(
        &self,
        output_path: Option<&Path>,
        filename: Option<&str>,
        options: &SvgRenderOptions,
    ) -> Result<PathBuf> {
        self.save_svg_with_postprocessor(output_path, filename, options, &mut |svg, minify, css| {
            Ok(super::apply_svg_post_processing(svg, minify, css))
        })
    }

    /// Save through the existing render/path/write lifecycle with one selected
    /// checked postprocessor at the original final render stage.
    ///
    /// # Errors
    /// Original fragment/callback/path/write errors propagate in that order;
    /// a failed postprocessor never opens or writes an output file.
    pub fn save_svg_with_postprocessor<F>(
        &self,
        output_path: Option<&Path>,
        filename: Option<&str>,
        options: &SvgRenderOptions,
        postprocess: &mut F,
    ) -> Result<PathBuf>
    where
        F: FnMut(
            &str,
            bool,
            bool,
        )
            -> std::result::Result<String, crate::rendering::aspect_grids::AspectListError>,
    {
        let style = options.style.unwrap_or(self.options.style);
        let suffix = match style {
            ChartStyle::Modern => " - Modern",
            ChartStyle::Classic => " - Classic",
        };
        let rendered = self
            .render_with_postprocessor(options, postprocess)
            .map_err(crate::rendering::aspect_grids::AspectListError::into_library_error)?;
        self.write_svg_to_disk(&rendered.svg, output_path, filename, suffix)
    }

    /// Save the standalone wheel with default rendering and home/filename rules.
    /// Returns the written path; see [`Self::save_wheel_svg_with_options`] for errors.
    pub fn save_wheel_svg(&self) -> Result<PathBuf> {
        self.save_wheel_svg_with_options(None, None, &SvgRenderOptions::default())
    }

    /// Render the wheel-only chart and write it to disk, returning the
    /// file path.
    ///
    /// Port of `ChartDrawer.save_wheel_only_svg_file`: same shape as
    /// [`ChartDrawer::save_svg`] with the `" - Modern Wheel Only"` /
    /// `" - Classic Wheel Only"` default-filename suffix.
    ///
    /// # Errors
    ///
    /// Returns [`KerykeionError::IoError`] when the home directory cannot
    /// be determined or the file cannot be written. Checked fragment arithmetic
    /// retains its invalid-input or unexpected category before path lookup/write.
    pub fn save_wheel_svg_with_options(
        &self,
        output_path: Option<&Path>,
        filename: Option<&str>,
        options: &SvgRenderOptions,
    ) -> Result<PathBuf> {
        self.save_wheel_svg_with_postprocessor(
            output_path,
            filename,
            options,
            &mut |svg, minify, css| Ok(super::apply_svg_post_processing(svg, minify, css)),
        )
    }

    /// Save through the existing render/path/write lifecycle with one selected
    /// checked postprocessor at the original final render stage.
    ///
    /// # Errors
    /// Original fragment/callback/path/write errors propagate in that order;
    /// a failed postprocessor never opens or writes an output file.
    pub fn save_wheel_svg_with_postprocessor<F>(
        &self,
        output_path: Option<&Path>,
        filename: Option<&str>,
        options: &SvgRenderOptions,
        postprocess: &mut F,
    ) -> Result<PathBuf>
    where
        F: FnMut(
            &str,
            bool,
            bool,
        )
            -> std::result::Result<String, crate::rendering::aspect_grids::AspectListError>,
    {
        let style = options.style.unwrap_or(self.options.style);
        let suffix = match style {
            ChartStyle::Modern => " - Modern Wheel Only",
            ChartStyle::Classic => " - Classic Wheel Only",
        };
        let rendered = self
            .render_wheel_with_postprocessor(options, postprocess)
            .map_err(crate::rendering::aspect_grids::AspectListError::into_library_error)?;
        self.write_svg_to_disk(&rendered.svg, output_path, filename, suffix)
    }

    /// Save the standalone aspect grid using default home/filename rules.
    /// Returns the written path; see [`Self::save_aspect_grid_svg_with_options`] for errors.
    pub fn save_aspect_grid_svg(&self) -> Result<PathBuf> {
        self.save_aspect_grid_svg_with_options(None, None, &SvgRenderOptions::default())
    }

    /// Render the aspect-grid-only chart and write it to disk, returning
    /// the file path.
    ///
    /// Port of `ChartDrawer.save_aspect_grid_only_svg_file`: same shape as
    /// [`ChartDrawer::save_svg`] with the `" - Aspect Grid Only"`
    /// default-filename suffix.
    ///
    /// # Errors
    ///
    /// Returns [`KerykeionError::IoError`] when the home directory cannot
    /// be determined or the file cannot be written.
    pub fn save_aspect_grid_svg_with_options(
        &self,
        output_path: Option<&Path>,
        filename: Option<&str>,
        options: &SvgRenderOptions,
    ) -> Result<PathBuf> {
        self.save_aspect_grid_svg_with_postprocessor(
            output_path,
            filename,
            options,
            &mut |svg, minify, css| Ok(super::apply_svg_post_processing(svg, minify, css)),
        )
    }

    /// Save through the existing render/path/write lifecycle with one selected
    /// checked postprocessor at the original final render stage.
    ///
    /// # Errors
    /// Original fragment/callback/path/write errors propagate in that order;
    /// a failed postprocessor never opens or writes an output file.
    pub fn save_aspect_grid_svg_with_postprocessor<F>(
        &self,
        output_path: Option<&Path>,
        filename: Option<&str>,
        options: &SvgRenderOptions,
        postprocess: &mut F,
    ) -> Result<PathBuf>
    where
        F: FnMut(
            &str,
            bool,
            bool,
        )
            -> std::result::Result<String, crate::rendering::aspect_grids::AspectListError>,
    {
        let rendered = self
            .render_aspect_grid_with_postprocessor(options, postprocess)
            .map_err(crate::rendering::aspect_grids::AspectListError::into_library_error)?;
        self.write_svg_to_disk(&rendered.svg, output_path, filename, " - Aspect Grid Only")
    }

    /// Write SVG content to disk and return the path.
    ///
    /// Port of `ChartDrawer._write_svg_to_disk`: `output_path` selects the
    /// directory (the user's home directory when `None`), `filename`
    /// overrides the stem (the [`ChartDrawer::default_filename`] stem with
    /// `default_suffix` otherwise). The stem is sanitized with
    /// [`sanitize_output_basename`] and the resolved target must stay
    /// inside the resolved output directory, so user-controlled subject
    /// names and custom filenames cannot traverse paths; like the source,
    /// a violation fails with an explicit refusal instead of writing.
    /// The content is written as UTF-8 bytes in one call and the written
    /// path is printed to stdout (`SVG Generated Correctly in: …`), like
    /// the source. A Rust `String` is always valid UTF-8, so the source
    /// un-encodable-content arm has no failure to mirror.
    ///
    /// # Errors
    ///
    /// Returns [`KerykeionError::IoError`] when the home directory cannot
    /// be determined, the target escapes the output directory, or the
    /// write fails (missing/read-only directory).
    fn write_svg_to_disk(
        &self,
        content: &str,
        output_path: Option<&Path>,
        filename: Option<&str>,
        default_suffix: &str,
    ) -> Result<PathBuf> {
        let base_name = filename
            .map(str::to_owned)
            .unwrap_or_else(|| self.default_filename(default_suffix));
        write_svg_file(content, output_path, &base_name)
    }
}

/// Write an already rendered UTF-8 SVG using the shared sanitized file owner.
///
/// The directory defaults to the user's home, and the filename is a stem without
/// an extension. Resolve and check the destination, write once, then emit the
/// ordinary application success notice. No renderer or model conversion runs.
///
/// # Errors
/// Returns the existing checked home-directory, path or file-write error.
pub fn write_svg_file(
    content: &str,
    output_path: Option<&Path>,
    filename: &str,
) -> Result<PathBuf> {
    let (path, notice) = write_svg_file_with_receipt(content, output_path, filename)?;
    println!("{notice}");
    Ok(path)
}

/// Write an SVG as in [`write_svg_file`] but return the path and success
/// message without printing. Bindings send the notice to their own stream
/// only after the write succeeds.
///
/// # Errors
/// Returns the same home-directory, path and write errors as [`write_svg_file`].
pub fn write_svg_file_with_receipt(
    content: &str,
    output_path: Option<&Path>,
    filename: &str,
) -> Result<(PathBuf, String)> {
    let output_directory: PathBuf = match output_path {
        Some(dir) => dir.to_path_buf(),
        None => default_output_dir()?,
    };
    let basename = format!("{}.svg", sanitize_output_basename(filename));
    let chartname = output_directory.join(&basename);

    // Defense in depth, like the source `resolve()` + `relative_to`
    // check: the sanitized stem cannot hold a separator, so the join
    // stays inside the directory by construction; the check below only
    // fires if the directory itself resolves outside itself.
    let resolved_directory = output_directory
        .canonicalize()
        .unwrap_or_else(|_| output_directory.clone());
    let resolved_chartname = resolved_directory.join(&basename);
    let notice = super::lifecycle::output_stages(
        || {
            if !resolved_chartname.starts_with(&resolved_directory) {
                return Err(KerykeionError::io_diagnostic(
                    resolved_chartname.display().to_string(),
                    format!(
                        "Refusing to write SVG outside the output directory: {} is not inside {}.",
                        resolved_chartname.display(),
                        resolved_directory.display()
                    ),
                    std::io::ErrorKind::PermissionDenied,
                ));
            }
            Ok(())
        },
        || Ok(content.as_bytes()),
        |bytes| {
            std::fs::write(&chartname, bytes).map_err(|exc| KerykeionError::from_io(
                chartname.display().to_string(),
                format!(
                    "Could not write the SVG to {chartname}: {exc}. Check the output directory exists and is writable.",
                    chartname = chartname.display()
                ),
                exc,
            ))
        },
        || format!("SVG Generated Correctly in: {}", chartname.display()),
    )?;
    Ok((chartname, notice))
}
