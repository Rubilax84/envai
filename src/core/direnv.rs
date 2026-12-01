//! Folders whose `.envrc` already picks a profile. direnv keeps a list of the
//! files its owner allowed, so nothing on the disk has to be searched.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use super::config::CONFIG_DIR_VAR;

const ALLOWED: &str = ".local/share/direnv/allow";

/// The folder and the profile its `.envrc` sets.
pub fn folders(home: &Path) -> BTreeMap<PathBuf, PathBuf> {
    let Ok(allowed) = fs::read_dir(home.join(ALLOWED)) else {
        return BTreeMap::new();
    };
    allowed
        .flatten()
        .filter_map(|entry| fs::read_to_string(entry.path()).ok())
        .filter_map(|text| {
            let file = PathBuf::from(text.trim());
            let profile = profile_in(&fs::read_to_string(&file).ok()?, home)?;
            Some((file.parent()?.to_path_buf(), profile))
        })
        .collect()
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
