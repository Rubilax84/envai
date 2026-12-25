//! The settings files Claude reads beside those envai hands it.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::core::nest::Nest;
use crate::core::plain_file;

const OF_A_PROJECT: [&str; 2] = [".claude/settings.json", ".claude/settings.local.json"];

/// Those of the project, for a start in `cwd`.
pub fn of_project(nest: &Nest, cwd: &Path) -> Vec<PathBuf> {
    between(nest.root(), cwd)
}

/// Those a copy of `project` would have for a start in `cwd`, where git
/// copies `files`. One it ignores stays behind, and one that lies behind a
/// link comes with the link.
pub fn copied(project: &Path, cwd: &Path, files: &[PathBuf]) -> Vec<PathBuf> {
    let mut found = between(project, cwd);
    found.retain(|file| {
        let name = file.strip_prefix(project).unwrap_or(file);
        files.iter().any(|copied| name.starts_with(copied))
    });
    found
}

fn between(root: &Path, cwd: &Path) -> Vec<PathBuf> {
    let inside = cwd.ancestors().take_while(|dir| dir.starts_with(root));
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
    let text = match plain_file::text(file) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_has_the_settings_git_copies_and_no_others() {
        let project = Path::new("/p");
        let copied = |files: &[&str]| -> Vec<String> {
            let files: Vec<PathBuf> = files.iter().map(PathBuf::from).collect();
            let found = copied(project, Path::new("/p/in"), &files);
            let shown = |path: PathBuf| path.to_str().unwrap().to_owned();
            found.into_iter().map(shown).collect()
        };
        let all = [
            ".claude/settings.json",
            "in/.claude/settings.local.json",
            "other/.claude/settings.json",
            "a.txt",
        ];
        assert_eq!(
            copied(&all),
            [
                "/p/in/.claude/settings.local.json",
                "/p/.claude/settings.json"
            ]
        );
        assert!(copied(&["a.txt", ".claude/settings.json.bak"]).is_empty());
        let behind_a_link = ["/p/.claude/settings.json", "/p/.claude/settings.local.json"];
        assert_eq!(copied(&[".claude"]), behind_a_link);
    }
}
