//! The one place where macOS and Linux part ways: which system this is, and
//! where it keeps what programs leave for a person. Everything else is told
//! an `Os` or the places it yields, so either system's way can be tried on
//! the other.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use super::trash::Trash;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Mac,
    Linux,
}

impl Os {
    /// Decided when envai is built: one program runs on one system. Any
    /// Unix but macOS keeps its things where Linux does.
    pub const fn here() -> Self {
        if cfg!(target_os = "macos") {
            Os::Mac
        } else {
            Os::Linux
        }
    }

    /// The computer envai runs on, as its texts name it to a person.
    pub const fn this_computer(self) -> &'static str {
        match self {
            Os::Mac => "this Mac",
            Os::Linux => "this computer",
        }
    }
}

/// This computer in what envai tells a person: "not installed on this Mac".
pub const THIS_COMPUTER: &str = Os::here().this_computer();

/// Where the system keeps what programs leave for a person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Places {
    pub os: Os,
    /// What may be deleted and made again.
    pub caches: PathBuf,
    /// Where programs keep their settings, each in a folder of its name.
    pub settings: PathBuf,
    pub trash: Trash,
}

impl Places {
    /// `var` reads the environment. On Linux an XDG variable counts only
    /// when it holds an absolute path, as the specification says; a relative
    /// one is ignored, not read from wherever envai was started.
    pub fn of(os: Os, home: &Path, var: impl Fn(&str) -> Option<OsString>) -> Self {
        match os {
            Os::Mac => Self {
                os,
                caches: home.join("Library/Caches"),
                settings: home.join("Library/Application Support"),
                trash: Trash::Mac(home.join(".Trash")),
            },
            Os::Linux => {
                let xdg = |name: &str, usual: &str| {
                    let said = var(name).map(PathBuf::from);
                    said.filter(|dir| dir.is_absolute())
                        .unwrap_or_else(|| home.join(usual))
                };
                Self {
                    os,
                    caches: xdg("XDG_CACHE_HOME", ".cache"),
                    settings: xdg("XDG_CONFIG_HOME", ".config"),
                    trash: Trash::Freedesktop(xdg("XDG_DATA_HOME", ".local/share").join("Trash")),
                }
            }
        }
    }
}
