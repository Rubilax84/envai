//! Folders whose `.envrc` already picks a profile. direnv keeps a list of the
//! files its owner allowed, so nothing on the disk has to be searched.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use super::claude::CONFIG_DIR_VAR;
use super::plain_file;

const ALLOWED: &str = ".local/share/direnv/allow";

/// The folder and the profile its `.envrc` sets, of those direnv would load.
pub fn folders(home: &Path) -> BTreeMap<PathBuf, PathBuf> {
    let Ok(allowed) = fs::read_dir(home.join(ALLOWED)) else {
        return BTreeMap::new();
    };
    allowed
        .flatten()
        .filter_map(|entry| {
            let file = PathBuf::from(plain_file::text(&entry.path()).ok()?.trim());
            let envrc = plain_file::bytes(&file).ok()?;
            if entry.file_name().to_str() != Some(&allowance(&file, &envrc)) {
                return None;
            }
            let profile = profile_in(std::str::from_utf8(&envrc).ok()?, home)?;
            Some((file.parent()?.to_path_buf(), profile))
        })
        .collect()
}

/// The name direnv gives the allowance of `file` holding `envrc`: its path
/// and what it held, hashed. A file changed since it was allowed has
/// another, and direnv does not load it.
pub fn allowance(file: &Path, envrc: &[u8]) -> String {
    let mut hash = Sha256::new();
    hash.update(file.as_os_str().as_encoded_bytes());
    hash.update(b"\n");
    hash.update(envrc);
    hex::encode(hash.finalize())
}

/// Reads an assignment; never runs the file.
fn profile_in(envrc: &str, home: &Path) -> Option<PathBuf> {
    let value = envrc.lines().rev().find_map(|line| {
        let line = line.trim();
        let line = line.strip_prefix("export ").map_or(line, str::trim_start);
        line.strip_prefix(CONFIG_DIR_VAR)?.strip_prefix('=')
    })?;
    let value = value.trim().trim_matches(['"', '\'']);
    let home = home.to_str()?;
    let path = value
        .replace("${HOME}", home)
        .replace("$HOME", home)
        .replacen(
            "~/",
            &format!("{home}/"),
            usize::from(value.starts_with("~/")),
        );
    let path = PathBuf::from(path.trim_end_matches('/'));
    path.is_absolute().then_some(path)
}
