//! Where a path typed or edited is, in the words the board uses: from the
//! repository root, whichever folder it was written from. Only the typed
//! path touches the disk (to resolve links); a claim read off the board is
//! never opened, so a claim cannot make envai read outside the repository.

use std::path::{Component, Path, PathBuf};

/// The checkout a command runs in and the folder it runs from.
pub struct Repo {
    root: PathBuf,
    cwd: PathBuf,
}

impl Repo {
    /// The nearest folder at or above `cwd` holding `.git`, else `cwd`.
    pub fn locate(cwd: &Path) -> Self {
        let root = cwd
            .ancestors()
            .find(|dir| dir.join(".git").exists())
            .unwrap_or(cwd);
        Self {
            root: resolved(root),
            cwd: cwd.to_owned(),
        }
    }

    /// `typed` from the repository root, as a claim names a file; none when
    /// it lies outside the repository. The root itself is `""`, which
    /// stands for every claim: asking about the whole repository is
    /// deliberate.
    pub fn relative(&self, typed: &Path) -> Option<String> {
        let inside = resolved(&self.cwd.join(typed));
        let from_root = inside.strip_prefix(&self.root).ok()?;
        Some(from_root.to_string_lossy().into_owned())
    }

    /// A sibling of the repository for a worktree of its own.
    pub fn parallel_folder(&self) -> String {
        let name = self
            .root
            .file_name()
            .map_or_else(|| "repo".into(), |name| name.to_string_lossy());
        format!("../{name}-parallel")
    }
}

/// `path` (absolute) with each link followed as far as the path exists, one
/// component at a time so `link/..` is the link's parent; what does not
/// exist is kept as written, `.` dropped and `..` taken by its words alone.
fn resolved(path: &Path) -> PathBuf {
    let mut real = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                real.pop();
            }
            other => {
                real.push(other);
                if let Ok(found) = real.canonicalize() {
                    real = found;
                }
            }
        }
    }
    real
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn repo() -> (tempfile::TempDir, Repo) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("proj");
        fs::create_dir_all(root.join(".git")).unwrap();
        fs::create_dir_all(root.join("sub")).unwrap();
        fs::write(root.join("sub/b.rs"), "").unwrap();
        let repo = Repo::locate(&root.join("sub"));
        (dir, repo)
    }

    #[test]
    fn a_path_is_read_from_the_folder_it_was_written_in_and_named_from_the_root() {
        let (dir, repo) = repo();
        assert_eq!(repo.relative(Path::new("b.rs")).unwrap(), "sub/b.rs");
        assert_eq!(repo.relative(Path::new("./b.rs")).unwrap(), "sub/b.rs");
        assert_eq!(repo.relative(Path::new("../sub/b.rs")).unwrap(), "sub/b.rs");
        let absolute = dir.path().join("proj/sub/b.rs");
        assert_eq!(repo.relative(&absolute).unwrap(), "sub/b.rs");
    }

    #[test]
    fn a_path_that_does_not_exist_is_cleaned_by_its_words_and_one_outside_is_none() {
        let (_dir, repo) = repo();
        assert_eq!(
            repo.relative(Path::new("new/./x/../y.rs")).unwrap(),
            "sub/new/y.rs"
        );
        assert_eq!(repo.relative(Path::new("../top.rs")).unwrap(), "top.rs");
        assert_eq!(repo.relative(Path::new("../../outside.rs")), None);
        assert_eq!(repo.relative(Path::new("/etc/passwd")), None);
    }

    #[test]
    fn the_root_itself_is_the_empty_path() {
        let (_dir, repo) = repo();
        assert_eq!(repo.relative(Path::new("..")).unwrap(), "");
    }

    #[test]
    fn a_link_is_followed_so_both_spellings_of_a_folder_meet() {
        let (dir, repo) = repo();
        let link = dir.path().join("link");
        std::os::unix::fs::symlink(dir.path().join("proj"), &link).unwrap();
        assert_eq!(repo.relative(&link.join("sub/b.rs")).unwrap(), "sub/b.rs");
    }

    #[test]
    fn the_worktree_folder_is_named_after_the_repository() {
        let (_dir, repo) = repo();
        assert_eq!(repo.parallel_folder(), "../proj-parallel");
    }
}
