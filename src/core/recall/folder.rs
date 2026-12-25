//! "This folder" for a recall without `--everywhere`: the folder, any folder
//! under it, and the git worktrees its repository lists that say so too
//! (`worktrees`), compared by path components, so a
//! sibling `<folder>-other` is never in it. A Claude project folder's slug
//! loses the difference between `/`, `-` and `.`, so a slug only says which
//! transcripts may be in the folder; the folder each one ran in decides, and
//! one whose folder is unknown is in none (`--everywhere` still finds it):
//! `proj.x` and `proj-x` share a slug, so no slug can stand for the folder.

use std::fs;
use std::path::{Path, PathBuf};

use super::worktrees;
use crate::core::talks;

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
        roots.extend(worktrees::of(cwd));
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

    /// A worktree `app` lists as `name`, at `at`, whose `.git` says `back`.
    fn worktree(app: &Path, name: &str, at: &Path, back: &str) {
        listed_worktree(app, name, &format!("{}\n", at.join(".git").display()));
        fs::create_dir_all(at).unwrap();
        fs::write(at.join(".git"), back).unwrap();
    }

    fn points_to(app: &Path, name: &str) -> String {
        let meta = app.join(".git/worktrees").join(name);
        format!("gitdir: {}\n", meta.display())
    }

    #[test]
    fn a_worktree_that_points_back_is_in_and_a_broken_listing_is_ignored() {
        let (_dir, app) = world();
        let work = app.parent().unwrap().to_path_buf();
        let wt = work.join("app-wt1");
        worktree(&app, "wt1", &wt, &points_to(&app, "wt1"));
        let relative = "gitdir: ../app/.git/worktrees/relative\n";
        worktree(&app, "relative", &work.join("app-rel"), relative);
        listed_worktree(&app, "relative", "../../../../app-rel/.git\n");
        listed_worktree(&app, "gone", "../../../../app-gone/.git\n");
        let gone = work.join("app-gone-too/.git");
        listed_worktree(&app, "gone-too", &gone.display().to_string());
        worktree(
            &app,
            "no-git",
            &work.join("app-x"),
            &points_to(&app, "no-git"),
        );
        listed_worktree(&app, "no-git", &work.join("app-x").display().to_string());
        // The word of another file than a `.git`.
        let note = work.join("app-note/note");
        listed_worktree(&app, "note", &note.display().to_string());
        fs::create_dir_all(note.parent().unwrap()).unwrap();
        fs::write(&note, points_to(&app, "note")).unwrap();
        fs::create_dir_all(app.join(".git/worktrees/empty")).unwrap();
        let here = ThisFolder::new(&app);
        assert!(here.holds(&wt.join("src")));
        assert!(here.holds(&work.join("app-rel")), "a relative listing");
        for outside in ["app-gone", "app-gone-too", "app-x", "app-note", "app-other"] {
            assert!(!here.holds(&work.join(outside)), "{outside}");
        }
    }

    #[test]
    fn a_folder_that_does_not_point_back_is_not_in_whatever_is_listed() {
        let (_dir, app) = world();
        let work = app.parent().unwrap().to_path_buf();
        let theirs = work.join("theirs");
        // A project of its own, and one's `.git` that says nothing usable.
        listed_worktree(&app, "own", &format!("{}\n", theirs.join(".git").display()));
        fs::create_dir_all(theirs.join(".git")).unwrap();
        for (n, back) in [
            "",
            "gitdir:",
            points_to(&app, "x2").trim_start_matches("gitdir: "),
            "gitdir: /nowhere",
            &points_to(&theirs, "tree"),
            &points_to(&app, "another"),
            &format!("{}/..\n", points_to(&app, "x7").trim_end()),
        ]
        .into_iter()
        .enumerate()
        {
            worktree(&app, &format!("x{n}"), &work.join(format!("tree{n}")), back);
        }
        fs::create_dir_all(app.join(".git/worktrees/another")).unwrap();
        // One of theirs, which points back to them.
        fs::create_dir_all(theirs.join(".git/worktrees/tree")).unwrap();
        worktree(
            &app,
            "tree",
            &work.join("tree"),
            &points_to(&theirs, "tree"),
        );
        let here = ThisFolder::new(&app);
        for outside in [
            "theirs", "tree", "tree0", "tree1", "tree2", "tree3", "tree4", "tree5", "tree6",
        ] {
            assert!(!here.holds(&work.join(outside)), "{outside}");
        }
    }

    /// The listing itself may be a link into another repository's, where
    /// everything points back.
    #[test]
    fn a_listing_reached_through_a_link_brings_nothing() {
        use std::os::unix::fs::symlink;
        for linked in ["", "worktrees", "worktrees/tree"] {
            let (_dir, app) = world();
            let work = app.parent().unwrap().to_path_buf();
            let theirs = work.join("theirs");
            worktree(
                &theirs,
                "tree",
                &work.join("tree"),
                &points_to(&theirs, "tree"),
            );
            assert!(ThisFolder::new(&theirs).holds(&work.join("tree")));
            let link = app.join(".git").join(linked);
            let link = link.components().as_path();
            fs::create_dir_all(link.parent().unwrap()).unwrap();
            symlink(theirs.join(".git").join(linked), link).unwrap();
            assert!(!ThisFolder::new(&app).holds(&work.join("tree")), "{linked}");
        }
    }

    /// The reverse road: a `.git` that is a file, or a `commondir`, that
    /// names another project's.
    #[test]
    fn a_folder_that_names_another_repository_as_its_own_takes_none_of_it() {
        let (_dir, app) = world();
        let work = app.parent().unwrap().to_path_buf();
        let theirs = work.join("theirs");
        worktree(
            &theirs,
            "tree",
            &work.join("tree"),
            &points_to(&theirs, "tree"),
        );
        let not_in = |app: &Path| {
            let here = ThisFolder::new(app);
            assert!(here.holds(app));
            for outside in ["theirs", "tree"] {
                assert!(!here.holds(&work.join(outside)), "{outside}");
            }
        };
        fs::write(app.join(".git"), points_to(&theirs, "tree")).unwrap();
        not_in(&app);
        fs::write(app.join(".git"), "gitdir: ../theirs/.git\n").unwrap();
        not_in(&app);
        fs::remove_file(app.join(".git")).unwrap();
        fs::create_dir(app.join(".git")).unwrap();
        fs::write(app.join(".git/commondir"), "../../theirs/.git\n").unwrap();
        not_in(&app);
    }

    #[test]
    fn a_listing_or_a_git_that_is_a_pipe_or_endless_is_passed_over() {
        let (_dir, app) = world();
        let work = app.parent().unwrap().to_path_buf();
        let (pipe, endless) = (work.join("pipe"), Path::new("/dev/zero"));
        let made = std::process::Command::new("mkfifo").arg(&pipe).status();
        assert!(made.unwrap().success());
        for (n, other) in [pipe.as_path(), endless].into_iter().enumerate() {
            let meta = app.join(format!(".git/worktrees/listing{n}"));
            fs::create_dir_all(&meta).unwrap();
            std::os::unix::fs::symlink(other, meta.join("gitdir")).unwrap();
            let (name, at) = (format!("git{n}"), work.join(format!("git{n}")));
            worktree(&app, &name, &at, "");
            fs::remove_file(at.join(".git")).unwrap();
            std::os::unix::fs::symlink(other, at.join(".git")).unwrap();
        }
        worktree(&app, "good", &work.join("good"), &points_to(&app, "good"));
        let (told, asked) = std::sync::mpsc::channel();
        let (at, good) = (app.clone(), work.join("good"));
        std::thread::spawn(move || told.send(ThisFolder::new(&at).holds(&good)));
        let answer = asked.recv_timeout(std::time::Duration::from_secs(10));
        assert_eq!(answer, Ok(true), "it waited, or lost the good one");
    }

    /// As git makes them itself, whichever way it writes the two paths.
    #[test]
    fn gits_own_worktrees_are_in_also_moved_and_locked() {
        let (_dir, app) = world();
        let work = app.parent().unwrap().to_path_buf();
        let git = |args: &[&str]| {
            let git = std::process::Command::new("git")
                .arg("-C")
                .arg(&app)
                .args(["-c", "user.name=a", "-c", "user.email=a@example.com"])
                .args(args)
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .output()
                .unwrap();
            assert!(git.status.success(), "{args:?}: {git:?}");
        };
        git(&["init", "-q"]);
        git(&["commit", "-q", "--allow-empty", "-m", "first"]);
        git(&["worktree", "add", "-q", "../plain"]);
        git(&["worktree", "add", "-q", "../before"]);
        git(&["worktree", "move", "../before", "../moved"]);
        git(&["worktree", "add", "-q", "../locked"]);
        git(&["worktree", "lock", "../locked"]);
        git(&["config", "worktree.useRelativePaths", "true"]);
        git(&["worktree", "add", "-q", "../relative"]);
        let here = ThisFolder::new(&app);
        for name in ["plain", "moved", "locked", "relative"] {
            assert!(here.holds(&work.join(name)), "{name}");
        }
        assert!(!here.holds(&work.join("before")));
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
