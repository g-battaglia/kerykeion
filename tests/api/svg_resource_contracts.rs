//! Selected SVG resources as observed through the public chart API.

use kerykeion_core::rendering::charts::{
    NativeSvgResources, RasterIo, SvgOptimizeOptions, SvgOptionValue, SvgRasterError, SvgRasterUrl,
    SvgResourceError, SvgResources, apply_svg_post_processing_with_resources, embed_svg_raster,
    fallback_minify_svg, optimize_svg_with_resources,
};
use std::{error::Error, fmt, io};

const HREF: &str = "assets\\photo.JPG";
const PATH: &str = "assets/photo.JPG";
const DATA_URI: &str = "data:image/jpeg;base64,/wE=";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Failure {
    Read,
    Warning,
    Restore,
}

impl fmt::Display for Failure {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Read => out.write_str("body read failed"),
            Self::Warning => out.write_str("warning writer failed"),
            Self::Restore => out.write_str("directory restore failed"),
        }
    }
}

impl Error for Failure {}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Scenario {
    Embed,
    EmptyBody,
    EmptyEncoding,
    ReadFailure,
    WarningFailure,
    RestoreFailure,
}

struct ParsedUrl {
    scheme: &'static str,
    path: String,
}

#[derive(Debug, PartialEq, Eq)]
enum Directory {
    Original,
    Input,
}

struct Printer;

struct RasterTrace {
    scenario: Scenario,
    calls: Vec<&'static str>,
}

impl RasterTrace {
    fn new(scenario: Scenario) -> Self {
        Self {
            scenario,
            calls: Vec::new(),
        }
    }
}

impl RasterIo for RasterTrace {
    type Error = Failure;
    type Url = ParsedUrl;
    type Part = String;
    type File = ();
    type Bytes = Vec<u8>;
    type Encoded = String;
    type Directory = Directory;
    type Printer = Printer;

    fn imports(&mut self) -> Result<(), Self::Error> {
        self.calls.push("imports");
        Ok(())
    }

    fn parse_url(&mut self, text: &str) -> Result<Self::Url, Self::Error> {
        self.calls.push("parse normalized url");
        assert_eq!(text, PATH);
        Ok(ParsedUrl {
            scheme: "",
            path: text.to_owned(),
        })
    }

    fn scheme(&mut self, url: &Self::Url) -> Result<Self::Part, Self::Error> {
        self.calls.push(match url.scheme {
            "" => "initial scheme",
            "file" => "selected scheme",
            scheme => panic!("unexpected scheme {scheme}"),
        });
        Ok(url.scheme.to_owned())
    }

    fn equal_text(&mut self, value: &Self::Part, text: &str) -> Result<bool, Self::Error> {
        self.calls.push(match text {
            "" => "check missing scheme",
            "file" => "check file scheme",
            other => panic!("unexpected comparison {other}"),
        });
        Ok(value == text)
    }

    fn not_equal_text(&mut self, value: &Self::Part, text: &str) -> Result<bool, Self::Error> {
        self.calls.push("check relative path");
        assert_eq!((value.as_str(), text), ("a", "/"));
        Ok(true)
    }

    fn file_scheme(&mut self, url: &Self::Url) -> Result<Self::Url, Self::Error> {
        self.calls.push("set file scheme");
        assert_eq!(url.scheme, "");
        Ok(ParsedUrl {
            scheme: "file",
            path: url.path.clone(),
        })
    }

    fn path(&mut self, url: &Self::Url) -> Result<Self::Part, Self::Error> {
        self.calls.push("file path");
        assert_eq!(url.scheme, "file");
        Ok(url.path.clone())
    }

    fn first(&mut self, path: &Self::Part) -> Result<Self::Part, Self::Error> {
        self.calls.push("first path character");
        assert_eq!(path, PATH);
        Ok(path.chars().next().unwrap().to_string())
    }

    fn has_input_filename(&mut self) -> Result<bool, Self::Error> {
        self.calls.push("input filename truth");
        Ok(true)
    }

    fn current_directory(&mut self) -> Result<Self::Directory, Self::Error> {
        self.calls.push("save directory");
        Ok(Directory::Original)
    }

    fn input_directory(&mut self) -> Result<Self::Directory, Self::Error> {
        self.calls.push("input directory");
        Ok(Directory::Input)
    }

    fn change_directory(
        &mut self,
        path: &Self::Directory,
        during: Option<&Self::Error>,
    ) -> Result<(), Self::Error> {
        match path {
            Directory::Input => {
                self.calls.push("enter input directory");
                assert_eq!(during, None);
            }
            Directory::Original => {
                self.calls.push("restore directory");
                let handling_warning = matches!(
                    self.scenario,
                    Scenario::WarningFailure | Scenario::RestoreFailure
                );
                assert_eq!(during, handling_warning.then_some(&Failure::Warning));
                if self.scenario == Scenario::RestoreFailure {
                    return Err(Failure::Restore);
                }
            }
        }
        Ok(())
    }

    fn open(&mut self, text: &str) -> Result<Self::File, Self::Error> {
        self.calls.push("open");
        assert_eq!(text, "file:assets/photo.JPG");
        Ok(())
    }

    fn read(&mut self, (): &Self::File) -> Result<Self::Bytes, Self::Error> {
        self.calls.push("read");
        match self.scenario {
            Scenario::Embed | Scenario::EmptyEncoding => Ok(vec![0xff, 1]),
            Scenario::EmptyBody => Ok(Vec::new()),
            _ => Err(Failure::Read),
        }
    }

    fn close(&mut self, (): &Self::File) -> Result<(), Self::Error> {
        self.calls.push("close");
        Ok(())
    }

    fn catches(&mut self, error: &Self::Error) -> Result<bool, Self::Error> {
        self.calls.push("match read failure");
        assert_eq!(error, &Failure::Read);
        Ok(true)
    }

    fn printer(&mut self, caught: &Self::Error) -> Result<Self::Printer, Self::Error> {
        self.calls.push("capture printer");
        assert_eq!(caught, &Failure::Read);
        Ok(Printer)
    }

    fn error_text(&mut self, error: &Self::Error) -> Result<String, Self::Error> {
        self.calls.push("format original failure");
        assert_eq!(error, &Failure::Read);
        Ok(error.to_string())
    }

    fn warning(
        &mut self,
        _printer: &Self::Printer,
        text: &str,
        caught: &Self::Error,
    ) -> Result<(), Self::Error> {
        self.calls.push("emit warning");
        assert_eq!(caught, &Failure::Read);
        assert_eq!(
            text,
            format!(
                "WARNING: Could not open file '{HREF}' for embedding. The raster image will be kept as a reference but might be invalid. (Exception details: body read failed)"
            )
        );
        match self.scenario {
            Scenario::WarningFailure | Scenario::RestoreFailure => Err(Failure::Warning),
            _ => Ok(()),
        }
    }

    fn bytes_truth(&mut self, data: &Self::Bytes) -> Result<bool, Self::Error> {
        self.calls.push("read bytes truth");
        Ok(!data.is_empty())
    }

    fn base64(&mut self, data: &Self::Bytes) -> Result<Self::Encoded, Self::Error> {
        self.calls.push("encode");
        assert_eq!(data.as_slice(), &[0xff, 1]);
        Ok(if self.scenario == Scenario::EmptyEncoding {
            ""
        } else {
            "/wE="
        }
        .to_owned())
    }

    fn encoded_truth(&mut self, data: &Self::Encoded) -> Result<bool, Self::Error> {
        self.calls.push("encoded bytes truth");
        Ok(!data.is_empty())
    }

    fn decode(&mut self, data: &Self::Encoded) -> Result<String, Self::Error> {
        self.calls.push("decode");
        assert_eq!(data, "/wE=");
        Ok(data.clone())
    }
}

const THROUGH_READ: &[&str] = &[
    "imports",
    "parse normalized url",
    "initial scheme",
    "check missing scheme",
    "set file scheme",
    "selected scheme",
    "check file scheme",
    "file path",
    "first path character",
    "check relative path",
    "input filename truth",
    "save directory",
    "input directory",
    "enter input directory",
    "open",
    "read",
];

#[test]
fn raster_callbacks_follow_relative_path_and_encoding_order() {
    let mut ineligible = RasterTrace::new(Scenario::Embed);
    assert_eq!(
        embed_svg_raster(&mut ineligible, "assets/photo.svg"),
        Ok(None)
    );
    assert_eq!(ineligible.calls, ["imports"]);

    let cases: [(Scenario, Option<&str>, &[&str]); 3] = [
        (
            Scenario::Embed,
            Some(DATA_URI),
            &["encode", "encoded bytes truth", "decode"],
        ),
        (Scenario::EmptyBody, None, &[]),
        (
            Scenario::EmptyEncoding,
            None,
            &["encode", "encoded bytes truth"],
        ),
    ];
    for (scenario, expected, encoding) in cases {
        let mut trace = RasterTrace::new(scenario);
        assert_eq!(
            embed_svg_raster(&mut trace, HREF),
            Ok(expected.map(str::to_owned))
        );
        let after_read = &["close", "restore directory", "read bytes truth"];
        assert_eq!(trace.calls, [THROUGH_READ, after_read, encoding].concat());
    }
}

#[test]
fn raster_warning_and_restore_keep_the_original_failure_active() {
    for (scenario, outcome) in [
        (Scenario::ReadFailure, Ok(None)),
        (Scenario::WarningFailure, Err(Failure::Warning)),
        (Scenario::RestoreFailure, Err(Failure::Restore)),
    ] {
        let mut trace = RasterTrace::new(scenario);
        assert_eq!(embed_svg_raster(&mut trace, HREF), outcome);
        let after_read: &[&str] = &[
            "match read failure",
            "capture printer",
            "format original failure",
            "emit warning",
            "restore directory",
        ];
        assert_eq!(trace.calls, [THROUGH_READ, after_read].concat());
    }
}

#[derive(Default)]
struct ResourceTrace {
    calls: Vec<&'static str>,
    warning_error: bool,
    raster_error: bool,
}

impl SvgResources for ResourceTrace {
    type Error = Failure;

    fn entity_warning(&mut self) -> Result<(), Self::Error> {
        self.calls.push("entity warning");
        if self.warning_error {
            Err(Failure::Warning)
        } else {
            Ok(())
        }
    }

    fn image(&mut self, href: &str) -> Result<Option<String>, Self::Error> {
        self.calls.push("image");
        assert_eq!(href, PATH);
        if self.raster_error {
            Err(Failure::Read)
        } else {
            Ok(Some(DATA_URI.to_owned()))
        }
    }
}

#[test]
fn checked_svg_resources_separate_admission_document_and_provider_failures() {
    let mut options = SvgOptimizeOptions::default();
    options
        .set("allow_xml_entities", SvgOptionValue::Boolean(true))
        .unwrap();
    options
        .set("max_input_bytes", SvgOptionValue::Integer(6))
        .unwrap();
    let mut trace = ResourceTrace::default();
    let error = optimize_svg_with_resources("<svg/> ", &options, &mut trace).unwrap_err();
    let SvgResourceError::Document(reason) = &error else {
        panic!("expected an admission failure, got {error}");
    };
    assert_eq!(
        reason.to_string(),
        "input is 7 bytes, exceeds max_input_bytes=6"
    );
    assert!(
        error
            .source()
            .is_some_and(|source| source.is::<kerykeion_core::rendering::charts::SvgMinifyError>())
    );
    assert!(trace.calls.is_empty());

    options
        .set("max_input_bytes", SvgOptionValue::None)
        .unwrap();
    let error = optimize_svg_with_resources("<html/>", &options, &mut trace).unwrap_err();
    let SvgResourceError::Document(reason) = &error else {
        panic!("expected the document error, got {error}");
    };
    assert_eq!(reason.to_string(), "document root must be svg");
    assert_eq!(trace.calls, ["entity warning"]);

    let mut trace = ResourceTrace {
        warning_error: true,
        ..ResourceTrace::default()
    };
    let error = optimize_svg_with_resources("<html/>", &options, &mut trace).unwrap_err();
    assert!(matches!(
        error,
        SvgResourceError::Resource(Failure::Warning)
    ));
    assert_eq!(
        error.source().unwrap().downcast_ref::<Failure>(),
        Some(&Failure::Warning)
    );
    assert_eq!(trace.calls, ["entity warning"]);
}

#[test]
fn svg_post_processing_uses_the_selected_resource_and_retains_its_fallback() {
    let svg = "<svg xmlns:xlink=\"http://www.w3.org/1999/xlink\">\n  <image xlink:href=\"assets/photo.JPG\"/>\n</svg>";
    let mut ok = ResourceTrace::default();
    let unminified = apply_svg_post_processing_with_resources(svg, false, false, &mut ok);
    assert_eq!(unminified, svg.replace('"', "'"));
    assert!(ok.calls.is_empty());

    let rendered = apply_svg_post_processing_with_resources(svg, true, false, &mut ok);
    assert!(rendered.contains(DATA_URI), "{rendered}");
    assert!(!rendered.contains(PATH), "{rendered}");
    assert_eq!(ok.calls, ["image"]);

    let mut failing = ResourceTrace {
        raster_error: true,
        ..ResourceTrace::default()
    };
    let error =
        optimize_svg_with_resources(svg, &SvgOptimizeOptions::default(), &mut failing).unwrap_err();
    let SvgResourceError::Resource(reason) = &error else {
        panic!("expected original provider failure, got {error}");
    };
    assert_eq!(*reason, Failure::Read);
    assert_eq!(error.source().unwrap().downcast_ref(), Some(&Failure::Read));
    assert_eq!(failing.calls, ["image"]);

    failing.calls.clear();
    let rendered = apply_svg_post_processing_with_resources(svg, true, false, &mut failing);
    assert_eq!(rendered, fallback_minify_svg(svg));
    assert_eq!(failing.calls, ["image"]);
}

#[test]
fn native_raster_url_and_error_payloads_are_public_without_io() {
    let mut native = NativeSvgResources::lazy(io::sink());
    let parsed: SvgRasterUrl = RasterIo::parse_url(&mut native, PATH).unwrap();
    assert_eq!(RasterIo::scheme(&mut native, &parsed).unwrap(), "");
    assert_eq!(RasterIo::path(&mut native, &parsed).unwrap(), PATH);
    let selected: SvgRasterUrl = RasterIo::file_scheme(&mut native, &parsed).unwrap();
    assert_eq!(RasterIo::scheme(&mut native, &selected).unwrap(), "file");
    assert_eq!(RasterIo::path(&mut native, &selected).unwrap(), PATH);

    let io_error = SvgRasterError::from(io::Error::other("supplied IO failure"));
    let SvgRasterError::Io(underlying) = &io_error else {
        panic!("expected original IO error, got {io_error}");
    };
    assert_eq!(underlying.kind(), io::ErrorKind::Other);
    assert_eq!(io_error.to_string(), "supplied IO failure");
    assert!(
        io_error
            .source()
            .is_some_and(|source| source.is::<io::Error>())
    );

    let http = SvgRasterError::Http("supplied transport failure".into());
    let SvgRasterError::Http(message) = &http else {
        panic!("expected original transport failure, got {http}");
    };
    assert_eq!(message, "supplied transport failure");
    assert_eq!(http.to_string(), *message);
    assert!(http.source().is_none());

    let Err(unsupported) = RasterIo::parse_url(&mut native, "https://[") else {
        panic!("invalid absolute URL must report its unsupported diagnostic");
    };
    let SvgRasterError::Unsupported(message) = &unsupported else {
        panic!("expected unsupported URL, got {unsupported}");
    };
    assert!(!message.is_empty());
    assert_eq!(unsupported.to_string(), *message);
    assert!(unsupported.source().is_none());
}
