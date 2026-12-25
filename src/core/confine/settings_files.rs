//! The settings files Claude reads beside those envai hands it.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::core::nest::Nest;

const OF_A_PROJECT: [&str; 2] = [".claude/settings.json", ".claude/settings.local.json"];

/// Those of the project, for a start in `cwd`.
pub fn with_the_project(nest: &Nest, cwd: &Path) -> Vec<PathBuf> {
    let inside = cwd
        .ancestors()
        .take_while(|dir| dir.starts_with(nest.root()));
    inside
        .flat_map(|dir| OF_A_PROJECT.map(|name| dir.join(name)))
        .collect()
}

pub enum Read {
    /// No such file, or an empty one.
    Nothing,
    Settings(Value),
    Unreadable,
}

pub fn read(file: &Path) -> Read {
    let text = match fs::read_to_string(file) {
        Ok(text) => text,
        Err(error) if error.kind() == ErrorKind::NotFound => return Read::Nothing,
        Err(_) => return Read::Unreadable,
    };
    if text.trim().is_empty() {
        return Read::Nothing;
    }
    match serde_json::from_str::<Value>(&text) {
        Ok(settings) if settings.is_object() => Read::Settings(settings),
        _ => Read::Unreadable,
    }
}
