//! A plugin's file, and which version of the plugin it is in. Agents keep each
//! version in a folder of its own, `plugins/cache/<marketplace>/<plugin>/
//! <version>`, so an update moves every file, the unchanged ones too.

use std::path::{Path, PathBuf};

/// Where a file of a plugin is.
#[derive(Debug, PartialEq, Eq)]
pub struct InPlugin<'a> {
    /// The folder of this version.
    pub root: &'a Path,
    pub version: &'a str,
    /// By its path in that folder.
    pub file: &'a Path,
}

impl<'a> InPlugin<'a> {
    /// None for a file that is in no version of a plugin.
    pub fn of(file: &'a Path) -> Option<Self> {
        let root = file.ancestors().skip(1).find(|root| {
            let cache = root.ancestors().nth(3);
            cache.is_some_and(|cache| cache.ends_with("plugins/cache"))
        })?;
        Some(Self {
            root,
            version: root.file_name()?.to_str()?,
            file: file.strip_prefix(root).ok()?,
        })
    }
}

/// The folder of the version of a plugin `file` is in.
pub fn plugin_of(file: &Path) -> Option<PathBuf> {
    InPlugin::of(file).map(|it| it.root.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_told_by_the_version_it_is_in() {
        let at = |path: &str| Path::new("/h/.claude/plugins/cache").join(path);
        let one = at("m/p/1.0/a/b.sh");
        let one = InPlugin::of(&one).unwrap();
        assert_eq!((one.root, one.version), (&*at("m/p/1.0"), "1.0"));
        assert_eq!(one.file, Path::new("a/b.sh"));
        for none in ["m/p/1.0", "m/p", "/h/.claude/skills/p/1.0/a.sh"] {
            assert_eq!(InPlugin::of(&at(none)), None, "{none}");
        }
    }
}
