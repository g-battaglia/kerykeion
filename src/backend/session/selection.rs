//! Typed selection of the existing native ephemeris owners.
use std::path::{Path, PathBuf};

/// Admitted owner construction parameters, retained across close and reopen.
/// File and directory admission is performed by the corresponding adapter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Selection {
    /// Reserved file-based selection.
    Swiss,
    /// Reserved analytical selection.
    Analytical,
    /// An explicitly admitted binary ephemeris file.
    File {
        /// Admitted binary ephemeris image to reopen on demand.
        path: PathBuf,
        /// Optional cache budget in bytes; `None` keeps the adapter default.
        cache: Option<usize>,
    },
    /// A complete binary ephemeris directory at the declared tier.
    Directory {
        /// Directory containing the binary ephemeris tier's files.
        path: PathBuf,
        /// Requested tier name, retained for adapter admission and reopen.
        tier: String,
        /// Optional cache budget in bytes; `None` keeps the adapter default.
        cache: Option<usize>,
    },
    /// Existing source-precedence setup, including its resolved identity.
    Setup {
        /// Explicit data directory, before configuration/default resolution.
        directory: Option<PathBuf>,
        /// Optional requested tier name, before setup resolves its default.
        tier: Option<String>,
        /// Optional configuration file consulted by the existing setup service.
        toml: Option<PathBuf>,
        /// Optional cache budget in bytes; `None` keeps the setup default.
        cache: Option<usize>,
        /// Whether setup includes the requested tier's cumulative data sources.
        cumulative: bool,
        /// Requested calculation-mode spelling.
        mode: String,
        /// Actual file or directory selected by a successful setup.
        resolved_path: Option<PathBuf>,
    },
    /// The immutable import request, resolved by the existing setup service.
    Import {
        /// Binary ephemeris path captured from the initial import configuration.
        path: PathBuf,
        /// Optional initial cache budget in bytes.
        cache: Option<usize>,
        /// Optional initial mode; `None` uses the setup default.
        mode: Option<String>,
    },
}
impl Default for Selection {
    /// Resolve the default LibEphemeris resources lazily, at owner construction.
    fn default() -> Self {
        Self::Import {
            path: PathBuf::new(),
            cache: None,
            mode: None,
        }
    }
}

impl Selection {
    /// Native engine identity used by existing public metadata.
    pub fn engine(&self) -> &'static str {
        match self {
            Self::Swiss => "swisseph",
            Self::Analytical => "analytical",
            _ => "leb",
        }
    }
    /// Module-style public label of the selected numerical engine.
    pub fn label(&self) -> &'static str {
        if self.engine() == "leb" {
            "libephemeris"
        } else {
            "swisseph"
        }
    }
    /// File/directory identity, or the resolved setup path when available.
    pub fn path(&self) -> Option<&Path> {
        match self {
            Self::File { path, .. } | Self::Directory { path, .. } | Self::Import { path, .. } => {
                Some(path)
            }
            Self::Setup { resolved_path, .. } => resolved_path.as_deref(),
            _ => None,
        }
    }
    /// Configured byte budget of the retained selection.
    pub fn cache(&self) -> Option<usize> {
        match self {
            Self::File { cache, .. }
            | Self::Directory { cache, .. }
            | Self::Setup { cache, .. }
            | Self::Import { cache, .. } => *cache,
            _ => None,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selection_retains_admitted_construction_values() {
        let value = Selection::Directory {
            path: "relative/data".into(),
            tier: "base".into(),
            cache: Some(4096),
        };
        assert_eq!(value.engine(), "leb");
        assert_eq!(value.label(), "libephemeris");
        assert_eq!(value.path(), Some(Path::new("relative/data")));
        assert_eq!(value.cache(), Some(4096));
        assert_eq!(Selection::Analytical.label(), "swisseph");
        assert_eq!(Selection::Swiss.engine(), "swisseph");
        assert_eq!(Selection::default().label(), "libephemeris");
    }
}
