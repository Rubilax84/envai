//! What the walls open in the home folder for builds: toolchains, their
//! caches one by one, and the logins that lie among them.

use crate::core::os::Os;

/// Toolchains and git settings most builds cannot do without. Of `~/.local`
/// only the programs and their libraries: beside them lie histories of
/// what was typed (atuin, fish) and other programs' data.
pub(super) const TOOLCHAINS: [&str; 17] = [
    ".gitconfig",
    ".config/git",
    ".local/bin",
    ".local/lib",
    ".local/pipx",
    ".local/share/uv",
    ".local/share/mise",
    ".nvm",
    ".volta",
    ".bun",
    ".npm",
    ".npmrc",
    ".cargo",
    ".rustup",
    ".pyenv",
    ".rbenv",
    "go",
];

/// The caches builds read, one by one: next to them lie the browsers'.
const MAC_CACHES: [&str; 13] = [
    "CocoaPods",
    "Homebrew",
    "Yarn",
    "deno",
    "go-build",
    "ms-playwright",
    "node-gyp",
    "org.swift.swiftpm",
    "pip",
    "pnpm",
    "pypoetry",
    "typescript",
    "uv",
];

/// The same where Linux keeps them: Yarn names its own in small letters
/// there, and CocoaPods has none.
const LINUX_CACHES: [&str; 12] = [
    "Homebrew",
    "deno",
    "go-build",
    "ms-playwright",
    "node-gyp",
    "org.swift.swiftpm",
    "pip",
    "pnpm",
    "pypoetry",
    "typescript",
    "uv",
    "yarn",
];

pub(super) fn caches_of(os: Os) -> &'static [&'static str] {
    match os {
        Os::Mac => &MAC_CACHES,
        Os::Linux => &LINUX_CACHES,
    }
}

/// Logins that lie among the toolchains.
pub(in crate::core) const CREDENTIALS: [&str; 4] = [
    ".cargo/credentials",
    ".cargo/credentials.toml",
    ".config/git/credentials",
    ".local/share/keyrings",
];
