//! "This folder" for a recall without `--everywhere`: the folder, any folder
//! under it, and the git worktrees its repository lists
//! (`<folder>/.git/worktrees/*/gitdir`), compared by path components, so a
//! sibling `<folder>-other` is never in it. A Claude project folder's slug
//! loses the difference between `/`, `-` and `.`, so a slug only says which
//! transcripts may be in the folder; the folder each one ran in decides, and
//! one whose folder is unknown is in none (`--everywhere` still finds it):
//! `proj.x` and `proj-x` share a slug, so no slug can stand for the folder.

use std::fs;
use std::path::{Path, PathBuf};

use crate::core::talks;

const GIT_DIR: &str = ".git";
const WORKTREES: &str = "worktrees";
const GITDIR_FILE: &str = "gitdir";

pub struct ThisFolder {
    roots: Vec<PathBuf>,
    slugs: Vec<String>,
}

impl ThisFolder {
    /// `cwd` as given and as resolved, and each worktree of its repository.
    pub fn new(cwd: &Path) -> Self {
        let mut roots = vec![cwd.to_path_buf()];
        if let Ok(real) = fs::canonicalize(cwd) {
            roots.push(real);
        }
        roots.extend(worktrees(cwd));
        Self::of(roots)
    }

    fn of(mut roots: Vec<PathBuf>) -> Self {
        roots.dedup();
        let slugs = roots.iter().map(|root| talks::slug(root)).collect();
        Self { roots, slugs }
    }

    /// The folder without its repository's worktrees elsewhere.
    pub fn alone(dir: &Path) -> Self {
        let mut roots = vec![dir.to_path_buf()];
        roots.extend(fs::canonicalize(dir));
        Self::of(roots)
    }

    /// `dir` is one of the roots or under one.
    pub fn holds(&self, dir: &Path) -> bool {
        self.roots.iter().any(|root| dir.starts_with(root))
    }

    /// A Claude project folder named `slug` may hold transcripts of this folder.
    pub fn may_hold(&self, slug: &str) -> bool {
        self.slugs.iter().any(|own| {
            slug.strip_prefix(own.as_str())
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('-'))
        })
    }

    /// A transcript that ran in `ran_in`: by that folder, never when unknown.
    pub fn holds_transcript(&self, ran_in: Option<&Path>) -> bool {
        ran_in.is_some_and(|dir| self.holds(dir))
    }
}

/// The folders of the worktrees `<cwd>/.git/worktrees/*/gitdir` names; a
/// relative one (`worktree.useRelativePaths`) is resolved from its listing.
fn worktrees(cwd: &Path) -> Vec<PathBuf> {
    let Ok(listed) = fs::read_dir(cwd.join(GIT_DIR).join(WORKTREES)) else {
        return Vec::new();
    };
    listed
        .flatten()
        .filter_map(|entry| {
            let gitdir = fs::read_to_string(entry.path().join(GITDIR_FILE)).ok()?;
            let git = PathBuf::from(gitdir.trim());
            if !git.ends_with(GIT_DIR) {
                return None;
            }
            let git = if git.is_absolute() {
                git
            } else {
                fs::canonicalize(entry.path().join(git)).ok()?
            };
            git.parent().map(Path::to_path_buf)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn world() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let app = fs::canonicalize(dir.path()).unwrap().join("work/app");
        fs::create_dir_all(&app).unwrap();
        (dir, app)
    }

    fn listed_worktree(app: &Path, name: &str, gitdir: &str) {
        let meta = app.join(".git/worktrees").join(name);
        fs::create_dir_all(&meta).unwrap();
        fs::write(meta.join("gitdir"), gitdir).unwrap();
    }

    #[test]
    fn the_folder_and_below_are_in_and_a_sibling_is_not() {
        let (_dir, app) = world();
        let here = ThisFolder::new(&app);
        let work = app.parent().unwrap();
        assert!(here.holds(&app));
        assert!(here.holds(&app.join("src/deep")));
        for outside in ["app-other", "apple", "app.x"] {
            assert!(!here.holds(&work.join(outside)), "{outside}");
        }
        assert!(!here.holds(work));
    }

    #[test]
    fn a_listed_worktree_is_in_and_a_broken_listing_is_ignored() {
        let (_dir, app) = world();
        let work = app.parent().unwrap().to_path_buf();
        let wt = work.join("app-wt1");
        listed_worktree(&app, "wt1", &format!("{}\n", wt.join(".git").display()));
        listed_worktree(&app, "relative", "../../../../app-rel/.git\n");
        fs::create_dir_all(work.join("app-rel/.git")).unwrap();
        listed_worktree(&app, "gone", "../../../../app-gone/.git\n");
        listed_worktree(
            &app,
            "no-git",
            &format!("{}\n", work.join("app-x").display()),
        );
        fs::create_dir_all(app.join(".git/worktrees/empty")).unwrap();
        let here = ThisFolder::new(&app);
        assert!(here.holds(&wt.join("src")));
        assert!(here.holds(&work.join("app-rel")), "a relative listing");
        for outside in ["app-gone", "app-x", "app-other"] {
            assert!(!here.holds(&work.join(outside)), "{outside}");
        }
    }

    #[test]
    fn a_slug_only_says_may_and_the_folder_it_ran_in_decides() {
        let (_dir, app) = world();
        let here = ThisFolder::new(&app);
        let own = talks::slug(&app);
        let sibling = format!("{own}-other");
        assert!(here.may_hold(&own));
        assert!(here.may_hold(&sibling));
        assert!(!here.may_hold(&format!("{own}le")));
        assert!(!here.may_hold("-elsewhere"));

        let other = app.parent().unwrap().join("app-other");
        assert!(!here.holds_transcript(Some(&other)));
        assert!(here.holds_transcript(Some(&app.join("other"))));
        assert!(here.holds_transcript(Some(&app)));
        assert!(!here.holds_transcript(None), "unknown is in no folder");
    }

    #[test]
    fn a_sibling_whose_slug_collides_is_not_in_the_folder() {
        let (_dir, app) = world();
        let dotted = app.parent().unwrap().join("proj.x");
        let dashed = app.parent().unwrap().join("proj-x");
        assert_eq!(talks::slug(&dotted), talks::slug(&dashed));
        let here = ThisFolder::new(&dotted);
        assert!(here.may_hold(&talks::slug(&dashed)));
        assert!(!here.holds_transcript(Some(&dashed)));
        assert!(here.holds_transcript(Some(&dotted)));
        assert!(!here.holds_transcript(None));
    }
}
