//! Which of Anthropic's builds of Claude Code runs here, by the name its
//! release manifest and its downloads give it.

use std::path::Path;

use anyhow::{Result, bail};

use super::os::Os;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    DarwinArm64,
    DarwinX64,
    LinuxArm64,
    LinuxX64,
    LinuxArm64Musl,
    LinuxX64Musl,
}

impl Platform {
    /// The build for this computer.
    pub fn here() -> Result<Self> {
        Self::of(Os::here(), std::env::consts::ARCH, Path::new("/"))
    }

    /// `arch` as Rust names it; `root` is where the system's own files
    /// begin, `/` but in tests.
    pub fn of(os: Os, arch: &str, root: &Path) -> Result<Self> {
        let musl = || is_musl(root, arch);
        Ok(match (os, arch) {
            (Os::Mac, "aarch64") => Self::DarwinArm64,
            (Os::Mac, "x86_64") => Self::DarwinX64,
            (Os::Linux, "aarch64") if musl() => Self::LinuxArm64Musl,
            (Os::Linux, "x86_64") if musl() => Self::LinuxX64Musl,
            (Os::Linux, "aarch64") => Self::LinuxArm64,
            (Os::Linux, "x86_64") => Self::LinuxX64,
            (os, arch) => bail!("Claude Code has no build for {arch} on {os:?}"),
        })
    }

    pub fn os(self) -> Os {
        match self {
            Self::DarwinArm64 | Self::DarwinX64 => Os::Mac,
            _ => Os::Linux,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::DarwinArm64 => "darwin-arm64",
            Self::DarwinX64 => "darwin-x64",
            Self::LinuxArm64 => "linux-arm64",
            Self::LinuxX64 => "linux-x64",
            Self::LinuxArm64Musl => "linux-arm64-musl",
            Self::LinuxX64Musl => "linux-x64-musl",
        }
    }
}

/// Programs here are loaded by musl, as on Alpine: its loader is there and
/// glibc's is not. A glibc system may carry musl's loader beside its own,
/// and runs the glibc build.
pub fn is_musl(root: &Path, arch: &str) -> bool {
    let musl = root.join(format!("lib/ld-musl-{arch}.so.1"));
    let glibc = match arch {
        "x86_64" => "lib64/ld-linux-x86-64.so.2",
        _ => &format!("lib/ld-linux-{arch}.so.1"),
    };
    musl.exists() && !root.join(glibc).exists()
}
