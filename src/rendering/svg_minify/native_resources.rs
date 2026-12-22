//! Native SVG resource primitives shared by library and standalone consumers.
//!
//! Embedding and resource-error policy belongs to the shared raster owner.
//! This adapter uses the shared native HTTP transport and caller-owned output
//! writers. It does not import a Python optimizer or implement another client.

use super::{RasterIo, SvgResources, embed_svg_raster};
use crate::subjects::location::HttpGeonamesTransport;
use base64::{Engine, engine::general_purpose::STANDARD};
use std::{
    cell::{OnceCell, RefCell},
    fmt, fs,
    io::{self, Read, Write},
    path::{Component, Path, PathBuf},
};

/// Original native IO/resource failure; unsupported capabilities are checked
/// failures, not caught into a fake successful raster-embedding result.
#[derive(Debug)]
pub enum SvgRasterError {
    /// Original file/read/output/current-directory failure.
    Io(io::Error),
    /// Existing transport or selected HTTP status diagnostic.
    Http(String),
    /// An actually unavailable URL/protocol capability.
    Unsupported(String),
}
impl fmt::Display for SvgRasterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => e.fmt(f),
            Self::Http(e) | Self::Unsupported(e) => e.fmt(f),
        }
    }
}
impl std::error::Error for SvgRasterError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            _ => None,
        }
    }
}
impl From<io::Error> for SvgRasterError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

/// Parsed fields needed by the shared raster policy. File-relative paths keep
/// their original lexical form instead of url::Url's absolute normalization.
pub struct SvgRasterUrl {
    scheme: String,
    path: String,
}
/// One open file/HTTP response, closed by the actual policy after its read.
pub struct SvgRasterFile {
    reader: RefCell<Option<Box<dyn Read>>>,
}

/// Native resources for [`super::optimize_svg_with_resources`].
///
/// The raster policy selects PNG, JPEG (`.jpg`) and GIF references. This provider
/// reads local `file:` URIs or HTTP/HTTPS responses and returns base64 data URIs;
/// relative file paths resolve against the process working directory. Resource
/// selection and IO occur only when the optimizer's image stage requests them.
/// One lazily constructed HTTP transport is reused within this resource owner.
///
/// Image-open/read/HTTP failures produce a notice on the supplied output writer and
/// leave the original image reference intact. Unsupported URI capabilities and
/// notice-write failures propagate through [`SvgRasterError`]. XML entity
/// warnings use the separate security writer when the selected options allow
/// entities. Images are read fully before encoding; this provider adds no image
/// size limit or image-content validation.
///
/// ```
/// use kerykeion_core::rendering::charts::{
///     NativeSvgResources, SvgOptimizeOptions, optimize_svg_with_resources,
/// };
///
/// let mut notices = Vec::new();
/// let mut resources = NativeSvgResources::lazy(&mut notices);
/// let output = optimize_svg_with_resources(
///     "<svg/>", &SvgOptimizeOptions::default(), &mut resources,
/// ).expect("valid literal SVG");
/// assert!(output.contains("<svg"));
/// ```
pub struct NativeSvgResources<'a, W: Write> {
    http: Option<&'a HttpGeonamesTransport>,
    default_http: OnceCell<HttpGeonamesTransport>,
    output: W,
    security_output: Box<dyn Write + 'a>,
    input: Option<PathBuf>,
}
impl<'a, W: Write> NativeSvgResources<'a, W> {
    /// Use the existing native transport only if an HTTP image is selected.
    /// File/data-free rendering does not construct a client or read TLS state.
    /// Raster notices are UTF-8 lines written to `output`; entity warnings use
    /// process stderr. Construction itself performs no IO and cannot fail.
    pub fn lazy(output: W) -> Self {
        Self::with_streams(output, Box::new(io::stderr()))
    }

    /// Route raster notices and XML security warnings to caller-owned writers.
    /// IO stays lazy; library bindings can retain their normal output channels
    /// without importing an external optimizer or constructing another client.
    /// Both writers receive UTF-8 notice lines. Their errors propagate during
    /// optimization; neither writer is flushed or closed by construction.
    pub fn with_streams(output: W, security_output: Box<dyn Write + 'a>) -> Self {
        Self {
            http: None,
            default_http: OnceCell::new(),
            output,
            security_output,
            input: None,
        }
    }
}
impl<W: Write> SvgResources for NativeSvgResources<'_, W> {
    type Error = SvgRasterError;
    fn entity_warning(&mut self) -> Result<(), Self::Error> {
        writeln!(
            self.security_output,
            "XML entities allowed: input must be trusted"
        )
        .map_err(Into::into)
    }
    fn image(&mut self, href: &str) -> Result<Option<String>, Self::Error> {
        embed_svg_raster(self, href)
    }
}

/// POSIX absolute path normalization without filesystem canonicalization or a
/// symlink lookup. Preserve the source's exactly-two-leading-slashes rule.
/// Relative paths are joined to the current directory before lexical `.`/`..`
/// normalization. Current-directory errors and non-POSIX prefixes return IO
/// errors; the function neither checks path existence nor changes directories.
fn absolute_directory(path: &Path) -> io::Result<PathBuf> {
    let path = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()?.join(path)
    };
    let bytes = path.as_os_str().as_encoded_bytes();
    let mut out = PathBuf::from(if bytes.starts_with(b"//") && !bytes.starts_with(b"///") {
        "//"
    } else {
        "/"
    });
    for item in path.components() {
        match item {
            Component::Normal(part) => out.push(part),
            Component::ParentDir => {
                out.pop();
            }
            Component::RootDir | Component::CurDir => {}
            Component::Prefix(_) => {
                return Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "non-POSIX SVG input path",
                ));
            }
        }
    }
    Ok(out)
}

impl<W: Write> RasterIo for NativeSvgResources<'_, W> {
    type Error = SvgRasterError;
    type Url = SvgRasterUrl;
    type Part = String;
    type File = SvgRasterFile;
    type Bytes = Vec<u8>;
    type Encoded = String;
    type Directory = PathBuf;
    type Printer = ();
    fn imports(&mut self) -> Result<(), Self::Error> {
        Ok(())
    }
    /// Parse a UTF-8 URI while retaining relative file paths lexically.
    /// Relative references are admitted without a scheme; invalid absolute
    /// URIs return `Unsupported`. Parsing itself performs no resource IO.
    fn parse_url(&mut self, text: &str) -> Result<Self::Url, Self::Error> {
        match url::Url::parse(text) {
            Ok(url) => {
                let scheme = url.scheme().to_owned();
                let path = if scheme == "file" {
                    let (_, tail) = text
                        .split_once(':')
                        .expect("a parsed file URI has a scheme delimiter");
                    if !tail.starts_with("//") {
                        tail.split_once(['?', '#'])
                            .map_or(tail, |(path, _)| path)
                            .to_owned()
                    } else {
                        url.path().to_owned()
                    }
                } else {
                    url.path().to_owned()
                };
                Ok(SvgRasterUrl { scheme, path })
            }
            Err(url::ParseError::RelativeUrlWithoutBase) => Ok(SvgRasterUrl {
                scheme: String::new(),
                path: text
                    .split_once(['?', '#'])
                    .map_or(text, |(path, _)| path)
                    .to_owned(),
            }),
            Err(e) => Err(SvgRasterError::Unsupported(e.to_string())),
        }
    }
    fn scheme(&mut self, url: &Self::Url) -> Result<String, Self::Error> {
        Ok(url.scheme.clone())
    }
    fn equal_text(&mut self, value: &Self::Part, text: &str) -> Result<bool, Self::Error> {
        Ok(value == text)
    }
    fn not_equal_text(&mut self, value: &Self::Part, text: &str) -> Result<bool, Self::Error> {
        Ok(value != text)
    }
    fn file_scheme(&mut self, url: &Self::Url) -> Result<Self::Url, Self::Error> {
        Ok(SvgRasterUrl {
            scheme: "file".into(),
            path: url.path.clone(),
        })
    }
    fn path(&mut self, url: &Self::Url) -> Result<String, Self::Error> {
        Ok(url.path.clone())
    }
    fn first(&mut self, path: &Self::Part) -> Result<String, Self::Error> {
        path.chars()
            .next()
            .map(|c| c.to_string())
            .ok_or_else(|| SvgRasterError::Unsupported("string index out of range".into()))
    }
    fn has_input_filename(&mut self) -> Result<bool, Self::Error> {
        Ok(self
            .input
            .as_ref()
            .is_some_and(|p| !p.as_os_str().is_empty()))
    }
    fn current_directory(&mut self) -> Result<PathBuf, Self::Error> {
        std::env::current_dir().map_err(Into::into)
    }
    /// Resolve the input SVG's parent directory, or return an invalid-input
    /// I/O error when no filename was supplied.
    fn input_directory(&mut self) -> Result<PathBuf, Self::Error> {
        absolute_directory(
            self.input
                .as_ref()
                .ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "SVG input filename is unavailable",
                    )
                })?
                .parent()
                .unwrap_or_else(|| Path::new("")),
        )
        .map_err(Into::into)
    }
    fn change_directory(
        &mut self,
        path: &PathBuf,
        _during: Option<&Self::Error>,
    ) -> Result<(), Self::Error> {
        std::env::set_current_dir(path).map_err(Into::into)
    }
    /// Open the policy-prepared file/HTTP/HTTPS URI and retain its reader.
    /// File URI escapes are decoded before opening; HTTP uses the owner's
    /// lazy shared transport. Body reading is deferred to `read`. Path,
    /// transport and unavailable-protocol errors retain their typed variants.
    fn open(&mut self, text: &str) -> Result<Self::File, Self::Error> {
        let reader: Box<dyn Read> = if let Some((scheme, tail)) = text.split_once(':') {
            match scheme.to_ascii_lowercase().as_str() {
                "file" => {
                    let path = if tail.starts_with("//") {
                        url::Url::parse(text)
                            .map_err(|e| SvgRasterError::Unsupported(e.to_string()))?
                            .to_file_path()
                            .map_err(|_| {
                                SvgRasterError::Unsupported("file URI is not a local path".into())
                            })?
                    } else {
                        let decoded = percent_encoding::percent_decode_str(tail)
                            .decode_utf8()
                            .map_err(|e| SvgRasterError::Unsupported(e.to_string()))?;
                        PathBuf::from(decoded.as_ref())
                    };
                    Box::new(fs::File::open(path)?)
                }
                "http" | "https" => {
                    let http = self.http.unwrap_or_else(|| {
                        self.default_http.get_or_init(HttpGeonamesTransport::new)
                    });
                    http.open_reader(text)
                        .map_err(|error| SvgRasterError::Http(error.to_string()))?
                }
                _ => {
                    return Err(SvgRasterError::Unsupported(format!(
                        "SVG raster protocol {scheme} is not yet implemented"
                    )));
                }
            }
        } else {
            return Err(SvgRasterError::Unsupported(
                "raster policy did not prepare a URI".into(),
            ));
        };
        Ok(SvgRasterFile {
            reader: RefCell::new(Some(reader)),
        })
    }
    /// Read the remaining image body into owned bytes, without a size cap.
    /// Original reader errors become `Io`. The reader remains owned until the
    /// surrounding raster policy closes it or drops the resource after failure.
    /// Reading a closed file returns an invalid-input I/O error.
    fn read(&mut self, file: &Self::File) -> Result<Vec<u8>, Self::Error> {
        let mut data = Vec::new();
        file.reader
            .borrow_mut()
            .as_mut()
            .ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidInput, "SVG raster file is closed")
            })?
            .read_to_end(&mut data)?;
        Ok(data)
    }
    fn close(&mut self, file: &Self::File) -> Result<(), Self::Error> {
        file.reader.borrow_mut().take();
        Ok(())
    }
    fn catches(&mut self, error: &Self::Error) -> Result<bool, Self::Error> {
        Ok(!matches!(error, SvgRasterError::Unsupported(_)))
    }
    fn printer(&mut self, _caught: &Self::Error) -> Result<(), Self::Error> {
        Ok(())
    }
    fn error_text(&mut self, error: &Self::Error) -> Result<String, Self::Error> {
        Ok(error.to_string())
    }
    fn warning(
        &mut self,
        _printer: &(),
        text: &str,
        _caught: &Self::Error,
    ) -> Result<(), Self::Error> {
        writeln!(self.output, "{text}").map_err(Into::into)
    }
    fn bytes_truth(&mut self, data: &Vec<u8>) -> Result<bool, Self::Error> {
        Ok(!data.is_empty())
    }
    fn base64(&mut self, data: &Vec<u8>) -> Result<String, Self::Error> {
        Ok(STANDARD.encode(data))
    }
    fn encoded_truth(&mut self, data: &String) -> Result<bool, Self::Error> {
        Ok(!data.is_empty())
    }
    fn decode(&mut self, data: &String) -> Result<String, Self::Error> {
        Ok(data.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rendering::charts::{SvgOptimizeOptions, optimize_svg_with_resources};

    struct Image(PathBuf);
    impl Drop for Image {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }

    fn image_path() -> Image {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        Image(
            std::env::temp_dir().join(format!("kerykeion-svg-{}-{unique}.png", std::process::id())),
        )
    }

    #[test]
    fn invalid_native_raster_state_returns_io_errors() {
        let mut resources = NativeSvgResources::lazy(io::sink());
        let file = SvgRasterFile {
            reader: RefCell::new(Some(Box::new(io::empty()))),
        };
        resources.close(&file).expect("close the test reader");
        let failures = [
            resources.input_directory().map(|_| ()),
            resources.read(&file).map(|_| ()),
        ];
        for failure in failures {
            let Err(SvgRasterError::Io(error)) = failure else {
                panic!("expected a raster I/O error");
            };
            assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
        }
    }

    #[test]
    fn native_resources_embed_a_local_image_with_the_source_format_profile() {
        let image = image_path();
        fs::write(&image.0, b"owned-raster").unwrap();
        let uri = url::Url::from_file_path(&image.0).unwrap();
        let svg = format!(
            "<!--before--><svg xmlns:xlink='http://www.w3.org/1999/xlink'><image xlink:href='{uri}'/></svg><!--after-->"
        );
        let mut notices = Vec::new();
        let mut security = Vec::new();
        let result = {
            let mut resources =
                NativeSvgResources::with_streams(&mut notices, Box::new(&mut security));
            optimize_svg_with_resources(&svg, &SvgOptimizeOptions::default(), &mut resources)
                .unwrap()
        };
        assert!(result.contains("data:image/png;base64,b3duZWQtcmFzdGVy"));
        assert!(result.starts_with("<?xml version="));
        assert!(result.contains("<!--before-->"));
        assert!(result.contains("<!--after-->"));
        assert!(notices.is_empty());
        assert!(security.is_empty());
    }

    #[test]
    fn native_resources_keep_unreadable_images_and_route_the_notice() {
        let image = image_path();
        let uri = url::Url::from_file_path(&image.0).unwrap();
        let svg = format!(
            "<svg xmlns:xlink='http://www.w3.org/1999/xlink'><image xlink:href='{uri}'/></svg>"
        );
        let mut notices = Vec::new();
        let mut resources = NativeSvgResources::with_streams(&mut notices, Box::new(io::sink()));
        let result =
            optimize_svg_with_resources(&svg, &SvgOptimizeOptions::default(), &mut resources)
                .unwrap();
        drop(resources);
        assert!(result.contains(uri.as_str()));
        assert!(String::from_utf8(notices).unwrap().starts_with(&format!(
            "WARNING: Could not open file '{uri}' for embedding."
        )));
    }
}
