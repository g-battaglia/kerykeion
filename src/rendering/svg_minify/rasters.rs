//! Selected raster embedding over narrow file/URL/encoding capabilities.
//!
//! Adapted from svg_polish/Scour's Apache-2.0 raster pass; attribution is retained
//! in the parent optimizer. This policy owns selection, URL fixups, read/close,
//! caught warning and finally-restoration order. Providers only supply current
//! object/stdlib primitives or the existing standalone file/HTTP services.

/// Capabilities actually consumed by one image's raster pass. Associated values
/// preserve current raw response/bytes/path lifetimes without model snapshots.
pub trait RasterIo {
    /// A provider's original checked IO/object exception.
    type Error;
    /// Current parsed URL object; field access is not captured eagerly.
    type Url;
    /// Current scheme/path/index result, preserving raw comparison protocols.
    type Part;
    /// Current open response/file retained through warning/restoration/encoding.
    type File;
    /// Bytes returned by the selected file's current read method.
    type Bytes;
    /// Current base64 result, truth-tested before decoding.
    type Encoded;
    /// Saved current directory, retaining its original representation.
    type Directory;
    /// Captured current print callable, retained across exception stringification.
    type Printer;

    /// Import/capture this image's base64 and urllib parse/request services.
    fn imports(&mut self) -> Result<(), Self::Error>;
    /// Parse the normalized selected URI through the existing URL primitive.
    fn parse_url(&mut self, text: &str) -> Result<Self::Url, Self::Error>;
    /// Read the current scheme; called at its actual source stage.
    fn scheme(&mut self, url: &Self::Url) -> Result<Self::Part, Self::Error>;
    /// Current equality/truth comparison against the actual literal operand.
    fn equal_text(&mut self, value: &Self::Part, text: &str) -> Result<bool, Self::Error>;
    /// Current non-equality protocol; it is not inferred by negating equality.
    fn not_equal_text(&mut self, value: &Self::Part, text: &str) -> Result<bool, Self::Error>;
    /// Apply parsed_url._replace(scheme="file"), preserving its current method.
    fn file_scheme(&mut self, url: &Self::Url) -> Result<Self::Url, Self::Error>;
    /// Read the current parsed path, only for selected file URLs.
    fn path(&mut self, url: &Self::Url) -> Result<Self::Part, Self::Error>;
    /// Current `path[0]` protocol, including its actual empty-path failure.
    fn first(&mut self, path: &Self::Part) -> Result<Self::Part, Self::Error>;
    /// Truth-test the current optional input filename without early lookup.
    fn has_input_filename(&mut self) -> Result<bool, Self::Error>;
    /// Read the current process directory immediately before changing it.
    fn current_directory(&mut self) -> Result<Self::Directory, Self::Error>;
    /// Apply the existing abspath(dirname(current infilename)) path primitive;
    /// this is a second filename read, after current_directory has completed.
    fn input_directory(&mut self) -> Result<Self::Directory, Self::Error>;
    /// Change directory. An active error preserves finally-block context when
    /// a current Python primitive itself raises during restoration.
    fn change_directory(
        &mut self,
        path: &Self::Directory,
        during: Option<&Self::Error>,
    ) -> Result<(), Self::Error>;
    /// Open the exact reconstructed URL with the current/selected IO service.
    fn open(&mut self, text: &str) -> Result<Self::File, Self::Error>;
    /// Call/read the open response's current read method without early capture.
    fn read(&mut self, file: &Self::File) -> Result<Self::Bytes, Self::Error>;
    /// Close only after a successful read; read failures retain Source ordering.
    fn close(&mut self, file: &Self::File) -> Result<(), Self::Error>;
    /// Whether the original failure matches the Source's Exception handler.
    fn catches(&mut self, error: &Self::Error) -> Result<bool, Self::Error>;
    /// Capture print inside the caught handler, before converting the message.
    fn printer(&mut self, caught: &Self::Error) -> Result<Self::Printer, Self::Error>;
    /// Convert the actual caught error through its current string primitive.
    fn error_text(&mut self, error: &Self::Error) -> Result<String, Self::Error>;
    /// Print one exact warning to the selected stdout. Keep the caught error
    /// active so a replaced print/stdout failure retains its original context.
    fn warning(
        &mut self,
        printer: &Self::Printer,
        text: &str,
        caught: &Self::Error,
    ) -> Result<(), Self::Error>;
    /// Truth-test the current read result; an empty body is not embedded.
    fn bytes_truth(&mut self, data: &Self::Bytes) -> Result<bool, Self::Error>;
    /// Encode through the existing native/current base64 service.
    fn base64(&mut self, data: &Self::Bytes) -> Result<Self::Encoded, Self::Error>;
    /// Truth-test the encoder result before looking up its decode method.
    fn encoded_truth(&mut self, data: &Self::Encoded) -> Result<bool, Self::Error>;
    /// Invoke the current decode() primitive with no invented arguments.
    fn decode(&mut self, data: &Self::Encoded) -> Result<String, Self::Error>;
}

/// Source POSIX basename/splitext eligibility, before URI normalization. Leading
/// dots alone do not form an extension; queries/backslashes are literal here.
pub(super) fn extension(href: &str) -> Option<&'static str> {
    let basename = href.rsplit('/').next().unwrap_or_default();
    let dot = basename.rfind('.')?;
    if !basename[..dot].chars().any(|c| c != '.') {
        return None;
    }
    match basename[dot + 1..].to_ascii_lowercase().as_str() {
        "png" => Some("png"),
        "jpg" => Some("jpg"),
        "gif" => Some("gif"),
        _ => None,
    }
}

/// Embed one image's bound href. Import calls occur even for ineligible hrefs,
/// like the Source helper. None means leave the original reference unchanged.
/// IO failures are warned/caught only around open/read/close; path preparation,
/// warning/restore failures and encoding failures propagate to the caller.
pub fn embed<I: RasterIo>(io: &mut I, href: &str) -> Result<Option<String>, I::Error> {
    io.imports()?;
    let Some(extension) = extension(href) else {
        return Ok(None);
    };
    let href_fixed = href.replace('\\', "/");
    let normalized = regex::Regex::new("file:/+")
        .expect("the static file URI regex is valid")
        .replace_all(&href_fixed, "file:///");
    let mut text = normalized.into_owned();
    let mut parsed = io.parse_url(&text)?;
    let scheme = io.scheme(&parsed)?;
    if io.equal_text(&scheme, "")? {
        parsed = io.file_scheme(&parsed)?;
        text = if text.starts_with('/') {
            format!("file://{text}")
        } else {
            format!("file:{text}")
        };
    }
    let mut saved = None;
    let scheme = io.scheme(&parsed)?;
    if io.equal_text(&scheme, "file")? {
        let path = io.path(&parsed)?;
        let first = io.first(&path)?;
        if io.not_equal_text(&first, "/")? && io.has_input_filename()? {
            saved = Some(io.current_directory()?);
            let directory = io.input_directory()?;
            io.change_directory(&directory, None)?;
        }
    }
    // Keep the actual open file alive through finally and base64, even when a
    // current read/close fails. Source does not close it in a read-error path.
    let mut file = None;
    let read = (|| {
        let opened = &*file.insert(io.open(&text)?);
        let data = io.read(opened)?;
        io.close(opened)?;
        Ok(data)
    })();
    let result = (|| match read {
        Ok(data) => Ok(Some(data)),
        Err(error) if io.catches(&error)? => {
            let printer = io.printer(&error)?;
            let message = format!(
                "WARNING: Could not open file '{href}' for embedding. The raster image will be kept as a reference but might be invalid. (Exception details: {})",
                io.error_text(&error)?
            );
            io.warning(&printer, &message, &error)?;
            Ok(None)
        }
        Err(error) => Err(error),
    })();
    if let Some(saved) = saved {
        io.change_directory(&saved, result.as_ref().err())?;
    }
    let Some(data) = result? else {
        return Ok(None);
    };
    if !io.bytes_truth(&data)? {
        return Ok(None);
    }
    let encoded = io.base64(&data)?;
    if !io.encoded_truth(&encoded)? {
        return Ok(None);
    }
    let mime = if extension == "jpg" {
        "jpeg"
    } else {
        extension
    };
    Ok(Some(format!(
        "data:image/{mime};base64,{}",
        io.decode(&encoded)?
    )))
}
