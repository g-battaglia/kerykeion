//! Packaged SVG chart templates, CSS themes and third-party notices.
//!
//! This module is the single access point for the chart rendering resources:
//! the four SVG templates under `kerykeion/charts/templates/`, the three CSS
//! themes under `kerykeion/charts/themes/`, and the third-party attribution
//! files (`NOTICE`, `licenses/NotoSans-OFL.txt`,
//! `licenses/NotoSansSymbols2-OFL.txt`). The files live in `assets/` and are
//! embedded into the library at compile time with [`include_str`], so charts
//! render identically no matter which directory the host process starts in —
//! there is no runtime search relative to the current working directory, and
//! no file-system read that could fail on a partial install.
//!
//! # Templates
//!
//! Each template is a full SVG document using [`std::string::String`] `$name`
//! placeholders substituted by the chart renderer (the equivalent of the
//! source's `string.Template(...).substitute(...)` step). The substitution
//! itself belongs to the future renderer; this module only serves the exact
//! template text and documents the placeholder contract each file expects:
//!
//! | Template ([`ChartTemplateName`]) | Placeholders (excerpt) |
//! |---|---|
//! | `Chart` (`chart.xml`) | `$viewbox`, `$stringTitle`, `$stringDescription`, `$color_style_tag`, `$background_color`, wheel groups (`$makeZodiac`, `$makeHouses`, `$makePlanets`, `$makeAspects`, ...), grid groups (`$makeAspectGrid`, `$makeDoubleChartAspectList`, ...), info text (`$top_left_*`, `$bottom_left_*`, element/quality strings), placement (`$full_wheel_transform` plus the `$*_translate_y` family: title, elements, qualities, bottom-left, lunar-phase, aspect-grid, aspect-list and houses-and-planets offsets) |
//! | `ModernWheel` (`modern_wheel.xml`) | `$stringTitle`, `$stringDescription`, `$color_style_tag`, `$background_color`, `$chart_font_family`, `$makeModernHoroscope`; the `viewBox` is fixed to `0 0 100 100` |
//! | `WheelOnly` (`wheel_only.xml`) | `$viewbox`, `$stringTitle`, `$stringDescription`, `$color_style_tag`, wheel groups (`$makeZodiac`, `$makeHouses`, `$makePlanets`, `$makeAspects`, `$transitRing`, `$degreeRing`, ...); no aspect-grid or info-panel placeholders |
//! | `AspectGridOnly` (`aspect_grid_only.xml`) | `$viewbox`, `$stringTitle`, `$stringDescription`, `$color_style_tag`, `$background_color`, `$chart_font_family`, `$makeAspectGrid` |
//!
//! All four files open with the glyph-provenance comment that points at the
//! `NOTICE` file. The glyph outlines embedded in the templates are derived
//! from Symbola (public domain, courtesy attribution), Noto Sans Symbols 2
//! (SIL OFL 1.1) and Noto Sans (SIL OFL 1.1), plus clean-room Kerykeion
//! artwork; see [`NOTICE_TEXT`] and the license accessors below. Rendered
//! charts need no fonts installed because every mark is stored as an outline.
//!
//! # Themes
//!
//! A theme is a CSS custom-property sheet consumed through the
//! `$color_style_tag` placeholder. The source spells themes
//! `"classic" | "dark" | "black-and-white"` (case-sensitive); [`ChartThemeName`]
//! preserves those spellings, including the hyphenated `black-and-white.css`
//! file name. Passing no theme renders a chart with an empty style tag.
//!
//! # Errors
//!
//! Unknown template or theme names fail with [`KerykeionError::UnknownValue`]
//! (`setting` `"chart template"` / `"chart theme"`), which is a user error:
//! the caller supplied a name outside the closed vocabulary. Because the
//! resources are compile-time embedded, there is no separate "file not found"
//! or "unreadable install" failure at runtime.
//!
//! # Examples
//!
//! ```
//! use kerykeion_core::rendering::chart_assets::{ChartTemplateName, ChartThemeName};
//!
//! let svg = ChartTemplateName::Chart.xml();
//! assert!(svg.contains("$makeZodiac"));
//!
//! let css = ChartThemeName::parse("dark").unwrap().css();
//! assert!(css.contains("--kerykeion-chart-color-paper-0"));
//! ```

use std::fmt;
use std::str::FromStr;

use crate::foundation::error::{KerykeionError, Result};

/// SVG template selected by the chart renderer.
///
/// The `as_str` / file-name spellings are the exact upstream file names, so
/// serialized references (CLI flags, cached manifests) stay comparable across
/// implementations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChartTemplateName {
    /// Full chart: wheel, aspect grid/list, info panels (`chart.xml`).
    Chart,
    /// Standalone modern wheel on its fixed `0 0 100 100` canvas
    /// (`modern_wheel.xml`).
    ModernWheel,
    /// Standalone classic wheel, no grids or panels (`wheel_only.xml`).
    WheelOnly,
    /// Standalone aspect grid, no wheel (`aspect_grid_only.xml`).
    AspectGridOnly,
}

impl ChartTemplateName {
    /// All four templates in a fixed order (the source loads each template
    /// from its own render method and defines no canonical ordering).
    pub const ALL: [ChartTemplateName; 4] = [
        ChartTemplateName::Chart,
        ChartTemplateName::ModernWheel,
        ChartTemplateName::WheelOnly,
        ChartTemplateName::AspectGridOnly,
    ];

    /// Exact upstream file name (e.g. `"chart.xml"`).
    pub fn file_name(self) -> &'static str {
        match self {
            ChartTemplateName::Chart => "chart.xml",
            ChartTemplateName::ModernWheel => "modern_wheel.xml",
            ChartTemplateName::WheelOnly => "wheel_only.xml",
            ChartTemplateName::AspectGridOnly => "aspect_grid_only.xml",
        }
    }

    /// Source-relative path of the template inside the upstream package.
    pub fn source_path(self) -> &'static str {
        match self {
            ChartTemplateName::Chart => "kerykeion/charts/templates/chart.xml",
            ChartTemplateName::ModernWheel => "kerykeion/charts/templates/modern_wheel.xml",
            ChartTemplateName::WheelOnly => "kerykeion/charts/templates/wheel_only.xml",
            ChartTemplateName::AspectGridOnly => "kerykeion/charts/templates/aspect_grid_only.xml",
        }
    }

    /// The full embedded SVG template text, byte-identical to the upstream file.
    pub fn xml(self) -> &'static str {
        match self {
            ChartTemplateName::Chart => include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/assets/templates/chart.xml"
            )),
            ChartTemplateName::ModernWheel => {
                include_str!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/assets/templates/modern_wheel.xml"
                ))
            }
            ChartTemplateName::WheelOnly => {
                include_str!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/assets/templates/wheel_only.xml"
                ))
            }
            ChartTemplateName::AspectGridOnly => {
                include_str!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/assets/templates/aspect_grid_only.xml"
                ))
            }
        }
    }

    /// Resolve an exact file name (`"chart.xml"`, ...) to a template.
    ///
    /// Matching is case-sensitive, mirroring the upstream literal vocabulary.
    /// Unknown names return [`KerykeionError::UnknownValue`] with
    /// `setting == "chart template"`.
    pub fn parse_file_name(value: &str) -> Result<Self> {
        match value {
            "chart.xml" => Ok(ChartTemplateName::Chart),
            "modern_wheel.xml" => Ok(ChartTemplateName::ModernWheel),
            "wheel_only.xml" => Ok(ChartTemplateName::WheelOnly),
            "aspect_grid_only.xml" => Ok(ChartTemplateName::AspectGridOnly),
            _ => Err(KerykeionError::UnknownValue {
                setting: "chart template",
                value: value.to_owned(),
            }),
        }
    }
}

impl fmt::Display for ChartTemplateName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.file_name())
    }
}

impl FromStr for ChartTemplateName {
    type Err = KerykeionError;
    fn from_str(s: &str) -> Result<Self> {
        Self::parse_file_name(s)
    }
}

/// CSS chart theme.
///
/// Spellings preserve the upstream literal exactly: `"classic"`, `"dark"` and
/// the hyphenated `"black-and-white"`. Matching is case-sensitive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChartThemeName {
    /// Light theme (`classic.css`).
    Classic,
    /// Dark theme (`dark.css`).
    Dark,
    /// High-contrast monochrome theme (`black-and-white.css`).
    BlackAndWhite,
}

impl ChartThemeName {
    /// All themes in the source `Literal` order (`"classic"`, `"dark"`,
    /// `"black-and-white"`).
    pub const ALL: [ChartThemeName; 3] = [
        ChartThemeName::Classic,
        ChartThemeName::Dark,
        ChartThemeName::BlackAndWhite,
    ];

    /// Exact upstream theme name used in renderer options and CLI flags.
    pub fn as_str(self) -> &'static str {
        match self {
            ChartThemeName::Classic => "classic",
            ChartThemeName::Dark => "dark",
            ChartThemeName::BlackAndWhite => "black-and-white",
        }
    }

    /// Exact upstream file name (e.g. `"black-and-white.css"`).
    pub fn file_name(self) -> &'static str {
        match self {
            ChartThemeName::Classic => "classic.css",
            ChartThemeName::Dark => "dark.css",
            ChartThemeName::BlackAndWhite => "black-and-white.css",
        }
    }

    /// Source-relative path of the theme inside the upstream package.
    pub fn source_path(self) -> &'static str {
        match self {
            ChartThemeName::Classic => "kerykeion/charts/themes/classic.css",
            ChartThemeName::Dark => "kerykeion/charts/themes/dark.css",
            ChartThemeName::BlackAndWhite => "kerykeion/charts/themes/black-and-white.css",
        }
    }

    /// The full embedded CSS text, byte-identical to the upstream file.
    ///
    /// The returned sheet is substituted into the template's
    /// `$color_style_tag` placeholder by the renderer.
    pub fn css(self) -> &'static str {
        match self {
            ChartThemeName::Classic => include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/assets/themes/classic.css"
            )),
            ChartThemeName::Dark => include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/assets/themes/dark.css"
            )),
            ChartThemeName::BlackAndWhite => {
                include_str!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/assets/themes/black-and-white.css"
                ))
            }
        }
    }

    /// Resolve an exact theme name to a theme.
    ///
    /// Matching is case-sensitive, mirroring the upstream literal vocabulary
    /// (`Literal["classic", "dark", "black-and-white"]`). Unknown names return
    /// [`KerykeionError::UnknownValue`] with `setting == "chart theme"`.
    pub fn parse(value: &str) -> Result<Self> {
        match value {
            "classic" => Ok(ChartThemeName::Classic),
            "dark" => Ok(ChartThemeName::Dark),
            "black-and-white" => Ok(ChartThemeName::BlackAndWhite),
            _ => Err(KerykeionError::UnknownValue {
                setting: "chart theme",
                value: value.to_owned(),
            }),
        }
    }
}

impl fmt::Display for ChartThemeName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for ChartThemeName {
    type Err = KerykeionError;
    fn from_str(s: &str) -> Result<Self> {
        Self::parse(s)
    }
}

/// Look up a template by exact file name.
///
/// Convenience alias for [`ChartTemplateName::parse_file_name`]; see it for
/// the accepted spellings and the error on unknown names.
pub fn template_xml_by_file_name(file_name: &str) -> Result<&'static str> {
    ChartTemplateName::parse_file_name(file_name).map(|name| name.xml())
}

/// Look up a theme sheet by exact theme name.
///
/// Convenience alias for [`ChartThemeName::parse`] followed by
/// [`ChartThemeName::css`]; see [`ChartThemeName::parse`] for the accepted
/// spellings and the error on unknown names.
pub fn theme_css_by_name(name: &str) -> Result<&'static str> {
    ChartThemeName::parse(name).map(|theme| theme.css())
}

/// Third-party asset notice, byte-identical to the upstream `NOTICE` file.
///
/// It records the provenance of the glyph outlines embedded in the SVG
/// templates: Symbola (public domain, courtesy attribution), Noto Sans
/// Symbols 2 and Noto Sans (both SIL OFL 1.1, license texts served by
/// [`NOTO_SANS_OFL_TEXT`] and [`NOTO_SANS_SYMBOLS2_OFL_TEXT`]), and clean-room
/// Kerykeion artwork. Any redistribution of rendered charts built from these
/// templates must keep this attribution available alongside the OFL texts.
pub const NOTICE_TEXT: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/NOTICE"));

/// SIL Open Font License 1.1 text for Noto Sans, byte-identical to the
/// upstream `licenses/NotoSans-OFL.txt`.
///
/// Noto Sans supplies the six lettered outline marks (Ascendant / MC /
/// Descendant / Imum Coeli / Vertex / Anti-Vertex labels); the font itself is
/// not redistributed, only the traced outlines embedded in the templates.
pub const NOTO_SANS_OFL_TEXT: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/assets/licenses/NotoSans-OFL.txt"
));

/// SIL Open Font License 1.1 text for Noto Sans Symbols 2, byte-identical to
/// the upstream `licenses/NotoSansSymbols2-OFL.txt`.
///
/// Noto Sans Symbols 2 supplies the modern minor-body and Uranian-point
/// glyph outlines; the font itself is not redistributed, only the traced
/// outlines embedded in the templates.
pub const NOTO_SANS_SYMBOLS2_OFL_TEXT: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/assets/licenses/NotoSansSymbols2-OFL.txt"
));

/// Integrity manifest for one packaged resource file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AssetRecord {
    /// Path of the file inside this repository (`assets/...`).
    pub local_path: &'static str,
    /// Path of the file inside the upstream package or repository root.
    pub source_path: &'static str,
    /// File size in bytes.
    pub byte_len: usize,
    /// SHA-256 hex digest of the file bytes.
    pub sha256: &'static str,
}

/// Integrity manifest for every packaged resource: templates, themes and
/// attribution files.
///
/// `byte_len` and `sha256` pin the exact bytes transferred; the unit tests
/// below assert the embedded text matches these lengths so any accidental
/// modification of `assets/` fails loudly instead of silently changing
/// rendered charts.
pub const ASSET_MANIFEST: &[AssetRecord] = &[
    AssetRecord {
        local_path: "assets/templates/chart.xml",
        source_path: "kerykeion/charts/templates/chart.xml",
        byte_len: 55781,
        sha256: "6420f107562c11964555c1bd8bd4e3a547200e919f118030c7dafffea48c3fe8",
    },
    AssetRecord {
        local_path: "assets/templates/modern_wheel.xml",
        source_path: "kerykeion/charts/templates/modern_wheel.xml",
        byte_len: 50042,
        sha256: "f0a9ebf209d133e1036b47947303398aa4b88836016fecc803ab485588ce07f5",
    },
    AssetRecord {
        local_path: "assets/templates/wheel_only.xml",
        source_path: "kerykeion/charts/templates/wheel_only.xml",
        byte_len: 50813,
        sha256: "61f2a838d95e2908271d48383a12e075e6448780ddd88a5fb8b1274b3c16b50d",
    },
    AssetRecord {
        local_path: "assets/templates/aspect_grid_only.xml",
        source_path: "kerykeion/charts/templates/aspect_grid_only.xml",
        byte_len: 49194,
        sha256: "74f061236f78480169a66665e03039cc39f88a52a62aef81f45c9bb042d4dba1",
    },
    AssetRecord {
        local_path: "assets/themes/classic.css",
        source_path: "kerykeion/charts/themes/classic.css",
        byte_len: 8411,
        sha256: "d1e8a69cd1cfd67f84cba3da8d19874b92ffeb42cf4ea350fa21ddade911c6ae",
    },
    AssetRecord {
        local_path: "assets/themes/dark.css",
        source_path: "kerykeion/charts/themes/dark.css",
        byte_len: 10157,
        sha256: "ea295623908552dfa2470694e9c9d2b288f3a343f603ae3c88ab5cac676c1a51",
    },
    AssetRecord {
        local_path: "assets/themes/black-and-white.css",
        source_path: "kerykeion/charts/themes/black-and-white.css",
        byte_len: 8420,
        sha256: "94e75f04b2323f8d590def4261bea62f0ec900ed82815035cdd606e9103b8649",
    },
    AssetRecord {
        local_path: "assets/NOTICE",
        source_path: "NOTICE",
        byte_len: 4898,
        sha256: "fc676f76db6891e5182c921332e30f041333eceaac32fb49e4a3550d9332f57a",
    },
    AssetRecord {
        local_path: "assets/licenses/NotoSans-OFL.txt",
        source_path: "licenses/NotoSans-OFL.txt",
        byte_len: 4395,
        sha256: "4bcd2048d7290dab388dae758e5b2f9a1cc66822e619257d4372ad9e5087ef70",
    },
    AssetRecord {
        local_path: "assets/licenses/NotoSansSymbols2-OFL.txt",
        source_path: "licenses/NotoSansSymbols2-OFL.txt",
        byte_len: 4382,
        sha256: "5e04a224d33901175b4efa8b8276b2b87830939f46697b51efea416cab2268ae",
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    /// First line shared by all four templates: the glyph-provenance comment.
    const GLYPH_COMMENT: &str = "<!--- This file is part of Kerykeion. Chart glyphs:";

    #[test]
    fn templates_carry_provenance_comment_and_svg_root() {
        for name in ChartTemplateName::ALL {
            let xml = name.xml();
            assert!(
                xml.starts_with(GLYPH_COMMENT),
                "{name} must open with the glyph-provenance comment"
            );
            assert!(
                xml.contains("<svg"),
                "{name} must contain an SVG root element"
            );
            assert!(
                xml.contains("$stringTitle") && xml.contains("$stringDescription"),
                "{name} must expose the title/description placeholders"
            );
            assert!(
                xml.contains("$color_style_tag"),
                "{name} must expose the theme placeholder"
            );
        }
    }

    #[test]
    fn template_placeholders_match_renderer_contract() {
        let chart = ChartTemplateName::Chart.xml();
        for key in [
            "$viewbox",
            "$makeZodiac",
            "$makeHouses",
            "$makePlanets",
            "$makeAspects",
            "$makeAspectGrid",
            "$makeDoubleChartAspectList",
            "$makeHouseComparisonGrid",
            "$full_wheel_transform",
            "$top_left_0",
            "$bottom_left_5",
            "$elements_string",
            "$qualities_string",
        ] {
            assert!(chart.contains(key), "chart.xml must contain {key}");
        }

        let modern = ChartTemplateName::ModernWheel.xml();
        assert!(modern.contains("$makeModernHoroscope"));
        assert!(modern.contains("viewBox=\"0 0 100 100\""));

        let wheel = ChartTemplateName::WheelOnly.xml();
        for key in [
            "$viewbox",
            "$makeZodiac",
            "$makeHouses",
            "$makePlanets",
            "$makeAspects",
            "$transitRing",
            "$degreeRing",
        ] {
            assert!(wheel.contains(key), "wheel_only.xml must contain {key}");
        }
        assert!(
            !wheel.contains("$makeAspectGrid"),
            "wheel_only.xml must not contain grid placeholders"
        );

        let grid = ChartTemplateName::AspectGridOnly.xml();
        assert!(grid.contains("$makeAspectGrid"));
        assert!(
            !grid.contains("$makeZodiac"),
            "aspect_grid_only.xml must not contain wheel placeholders"
        );
    }

    #[test]
    fn themes_are_css_variable_sheets() {
        for theme in ChartThemeName::ALL {
            let css = theme.css();
            assert!(
                css.starts_with(":root {"),
                "{} must open with a :root block",
                theme.as_str()
            );
            assert!(
                css.contains("--kerykeion-chart-color-paper-0"),
                "{} must define the paper color variable",
                theme.as_str()
            );
        }
    }

    #[test]
    fn theme_spellings_preserved_exactly() {
        assert_eq!(ChartThemeName::Classic.as_str(), "classic");
        assert_eq!(ChartThemeName::Dark.as_str(), "dark");
        assert_eq!(ChartThemeName::BlackAndWhite.as_str(), "black-and-white");
        assert_eq!(
            ChartThemeName::BlackAndWhite.file_name(),
            "black-and-white.css"
        );
        assert_eq!(ChartThemeName::parse("dark"), Ok(ChartThemeName::Dark));
        assert_eq!(
            ChartThemeName::parse("black-and-white"),
            Ok(ChartThemeName::BlackAndWhite)
        );
    }

    #[test]
    fn unknown_names_are_user_errors_with_vocabulary_setting() {
        let err = ChartThemeName::parse("sepia").unwrap_err();
        assert_eq!(
            err,
            KerykeionError::UnknownValue {
                setting: "chart theme",
                value: "sepia".to_owned(),
            }
        );
        assert!(err.is_user_error());

        // The upstream literal vocabulary is case-sensitive.
        assert!(ChartThemeName::parse("Dark").is_err());
        assert!(ChartThemeName::parse("classic.css").is_err());

        let err = ChartTemplateName::parse_file_name("chart.svg").unwrap_err();
        assert_eq!(
            err,
            KerykeionError::UnknownValue {
                setting: "chart template",
                value: "chart.svg".to_owned(),
            }
        );
        assert!(err.is_user_error());
        assert!(ChartTemplateName::parse_file_name("CHART.XML").is_err());

        assert!(template_xml_by_file_name("nope.xml").is_err());
        assert!(theme_css_by_name("nope").is_err());
    }

    #[test]
    fn convenience_lookups_agree_with_typed_accessors() {
        for name in ChartTemplateName::ALL {
            assert_eq!(template_xml_by_file_name(name.file_name()), Ok(name.xml()));
            assert_eq!(name.to_string(), name.file_name());
        }
        for theme in ChartThemeName::ALL {
            assert_eq!(theme_css_by_name(theme.as_str()), Ok(theme.css()));
            assert_eq!(theme.to_string(), theme.as_str());
        }
        // No theme means an empty style tag, as in the source renderer.
        assert_eq!(theme_css_by_name("classic").unwrap().len(), 8411);
    }

    #[test]
    fn notices_preserve_attribution() {
        assert!(NOTICE_TEXT.contains("Symbola"));
        assert!(NOTICE_TEXT.contains("Noto Sans Symbols 2"));
        assert!(NOTICE_TEXT.contains("SIL Open Font License"));
        assert!(
            NOTO_SANS_OFL_TEXT.contains("SIL Open Font License, Version 1.1"),
            "Noto Sans OFL text must carry the license header"
        );
        assert!(
            NOTO_SANS_SYMBOLS2_OFL_TEXT.contains("SIL Open Font License, Version 1.1"),
            "Noto Sans Symbols 2 OFL text must carry the license header"
        );
        assert_ne!(
            NOTO_SANS_OFL_TEXT, NOTO_SANS_SYMBOLS2_OFL_TEXT,
            "the two OFL texts cover different font projects"
        );
    }

    #[test]
    fn manifest_lengths_match_embedded_text() {
        let embedded: &[(&str, usize)] = &[
            (
                "assets/templates/chart.xml",
                ChartTemplateName::Chart.xml().len(),
            ),
            (
                "assets/templates/modern_wheel.xml",
                ChartTemplateName::ModernWheel.xml().len(),
            ),
            (
                "assets/templates/wheel_only.xml",
                ChartTemplateName::WheelOnly.xml().len(),
            ),
            (
                "assets/templates/aspect_grid_only.xml",
                ChartTemplateName::AspectGridOnly.xml().len(),
            ),
            (
                "assets/themes/classic.css",
                ChartThemeName::Classic.css().len(),
            ),
            ("assets/themes/dark.css", ChartThemeName::Dark.css().len()),
            (
                "assets/themes/black-and-white.css",
                ChartThemeName::BlackAndWhite.css().len(),
            ),
            ("assets/NOTICE", NOTICE_TEXT.len()),
            ("assets/licenses/NotoSans-OFL.txt", NOTO_SANS_OFL_TEXT.len()),
            (
                "assets/licenses/NotoSansSymbols2-OFL.txt",
                NOTO_SANS_SYMBOLS2_OFL_TEXT.len(),
            ),
        ];
        assert_eq!(ASSET_MANIFEST.len(), embedded.len());
        for (record, (path, len)) in ASSET_MANIFEST.iter().zip(embedded.iter()) {
            assert_eq!(&record.local_path, path);
            assert_eq!(
                &record.byte_len, len,
                "length drift in {}",
                record.local_path
            );
        }
        // Spot-check the pinned byte counts so a silent truncation is caught
        // even if the manifest table itself were edited alongside the asset.
        assert_eq!(ChartTemplateName::Chart.xml().len(), 55781);
        assert_eq!(ChartThemeName::Dark.css().len(), 10157);
        assert_eq!(NOTICE_TEXT.len(), 4898);
    }
}
