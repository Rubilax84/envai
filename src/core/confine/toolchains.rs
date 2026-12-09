//! What the walls open in the home folder for builds: toolchains, their
//! caches one by one, and the logins that lie among them.

use std::path::PathBuf;

use crate::core::os::Os;
use crate::core::paths::Paths;

/// Toolchains and git settings most builds cannot do without. Of `~/.local`
/// only the programs and their libraries: beside them lie histories of
/// what was typed (atuin, fish) and other programs' data.
const TOOLCHAINS: [&str; 17] = [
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

fn caches_of(os: Os) -> &'static [&'static str] {
    match os {
        Os::Mac => &MAC_CACHES,
        Os::Linux => &LINUX_CACHES,
    }
}

/// What builds read in the home folder: the toolchains, then the caches.
pub(in crate::core) fn builds(paths: &Paths) -> Vec<PathBuf> {
    let toolchains = TOOLCHAINS.iter().map(|name| paths.home.join(name));
    let (os, caches) = (paths.places.os, &paths.places.caches);
    let caches = caches_of(os).iter().map(|name| caches.join(name));
    toolchains.chain(caches).collect()
}

/// Logins that lie among the toolchains.
pub(in crate::core) const CREDENTIALS: [&str; 4] = [
    ".cargo/credentials",
    ".cargo/credentials.toml",
    ".config/git/credentials",
    ".local/share/keyrings",
];
