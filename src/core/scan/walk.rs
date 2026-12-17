//! The files the places hold. A folder is read to a depth, without `.git`
//! and `node_modules`; links are followed, but no file or folder is taken
//! twice, so a link back up ends the walk instead of looping. What is not
//! there is no file; what is there and cannot be read is said.

use std::collections::HashSet;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use super::places::Place;

/// How deep a folder is read, the folder itself being 0.
pub const DEPTH: usize = 8;
/// How many files are taken at most.
pub const FILES: usize = 20_000;
/// What an agent reads as a page of text, where an HTML comment is hidden.
const MARKUP: [&str; 4] = ["md", "mdx", "markdown", "txt"];
/// What else it reads as text: scripts a skill carries, settings, and a
/// file without an ending.
const CODE: [&str; 17] = [
    "sh", "bash", "zsh", "fish", "py", "js", "mjs", "cjs", "ts", "rb", "pl", "ps1", "json", "toml",
    "yaml", "yml", "",
];

/// How a file is read, by its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Markup,
    Code,
    /// Only looked at for a program, in a folder.
    Other,
}

impl Kind {
    pub fn of(path: &Path) -> Self {
        let ending = path.extension().and_then(|it| it.to_str()).unwrap_or("");
        let ending = ending.to_ascii_lowercase();
        if MARKUP.contains(&ending.as_str()) {
            Self::Markup
        } else if CODE.contains(&ending.as_str()) {
            Self::Code
        } else {
            Self::Other
        }
    }
}
/// Folders no agent reads instructions from, and that can be vast.
const SKIPPED: [&str; 2] = [".git", "node_modules"];

/// How far a walk goes.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub depth: usize,
    pub files: usize,
}

pub const LIMITS: Limits = Limits {
    depth: DEPTH,
    files: FILES,
};

/// A file found, by its real path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Taken {
    pub path: PathBuf,
    /// How it is read, by the name it was found by.
    pub kind: Kind,
    /// Found in a folder: a program there is a finding.
    pub in_tree: bool,
}

/// What the walk found.
#[derive(Debug, Default)]
pub struct Walked {
    pub files: Vec<Taken>,
    /// What is there and could not be read, and why.
    pub unreadable: Vec<(PathBuf, String)>,
    /// What is named as a file and is none: a pipe or a device.
    pub not_files: Vec<PathBuf>,
    /// The place it stopped in, having taken as many files as it takes.
    pub stopped_in: Option<PathBuf>,
}

pub fn walk(places: &[Place], limits: Limits) -> Walked {
    let mut walker = Walker {
        limits,
        seen: HashSet::new(),
        walked: Walked::default(),
    };
    for place in places {
        if walker.walked.stopped_in.is_some() {
            break;
        }
        match place {
            Place::File(path) => walker.file(path),
            Place::Tree(root) => walker.tree(root),
        }
    }
    walker.walked
}

struct Walker {
    limits: Limits,
    /// Real paths of the files and folders taken.
    seen: HashSet<PathBuf>,
    walked: Walked,
}

impl Walker {
    fn file(&mut self, path: &Path) {
        if let Some(found) = self.found(path) {
            if found.is_dir() {
                return self.tree(path);
            }
            if let Some(real) = self.real(path) {
                self.take_file(path, real, &found, false);
            }
        }
    }

    /// A regular file taken; anything else named as one (a pipe, a device)
    /// only noted, never to be opened.
    fn take_file(&mut self, path: &Path, real: PathBuf, found: &fs::Metadata, in_tree: bool) {
        match found.is_file() {
            true => self.take(path, real, in_tree),
            false if self.seen.insert(real.clone()) => self.walked.not_files.push(real),
            false => {}
        }
    }

    /// The folder and those in it, each by its real path, which only a
    /// link needs asked of the system: below a real folder, a name that is
    /// no link is a real path already.
    fn tree(&mut self, root: &Path) {
        let Some(found) = self.found(root) else {
            return;
        };
        let Some(real) = self.real(root) else {
            return;
        };
        if !found.is_dir() {
            return self.take_file(root, real, &found, true);
        }
        let mut folders = vec![(root.to_path_buf(), real, 0)];
        while let Some((dir, real_dir, depth)) = folders.pop() {
            if self.walked.stopped_in.is_some() {
                return;
            }
            if !self.seen.insert(real_dir.clone()) {
                continue;
            }
            let entries = match fs::read_dir(&dir) {
                Ok(entries) => entries,
                Err(error) => {
                    self.unreadable(&real_dir, &error);
                    continue;
                }
            };
            for entry in entries {
                let (path, kind) =
                    match entry.and_then(|entry| Ok((entry.path(), entry.file_type()?))) {
                        Ok(found) => found,
                        Err(error) => {
                            self.unreadable(&real_dir, &error);
                            continue;
                        }
                    };
                let Some(name) = path.file_name() else {
                    continue;
                };
                if SKIPPED.iter().any(|skipped| name == *skipped) {
                    continue;
                }
                let (is_dir, real) = match kind.is_symlink() {
                    false => (kind.is_dir(), real_dir.join(name)),
                    true => match self.found(&path).zip(self.real(&path)) {
                        Some((found, real)) if found.is_dir() || found.is_file() => {
                            (found.is_dir(), real)
                        }
                        _ => continue,
                    },
                };
                if is_dir && depth < self.limits.depth {
                    folders.push((path, real, depth + 1));
                } else if !is_dir && (kind.is_file() || kind.is_symlink()) {
                    self.take(&path, real, true);
                }
            }
        }
    }

    /// What is at `path`, through a link; none where nothing is.
    fn found(&mut self, path: &Path) -> Option<fs::Metadata> {
        match fs::metadata(path) {
            Ok(found) => Some(found),
            Err(error) => {
                self.unreadable(path, &error);
                None
            }
        }
    }

    fn real(&mut self, path: &Path) -> Option<PathBuf> {
        match fs::canonicalize(path) {
            Ok(real) => Some(real),
            Err(error) => {
                self.unreadable(path, &error);
                None
            }
        }
    }

    fn take(&mut self, path: &Path, real: PathBuf, in_tree: bool) {
        if self.seen.contains(&real) {
            return;
        }
        if self.walked.files.len() >= self.limits.files {
            self.walked.stopped_in = Some(path.to_path_buf());
            return;
        }
        self.seen.insert(real.clone());
        self.walked.files.push(Taken {
            kind: Kind::of(path),
            path: real,
            in_tree,
        });
    }

    /// Nothing there is nothing to read; anything else is said.
    fn unreadable(&mut self, path: &Path, error: &io::Error) {
        if error.kind() != ErrorKind::NotFound {
            let why = error.to_string();
            self.walked.unreadable.push((path.to_path_buf(), why));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::{PermissionsExt, symlink};

    use super::*;

    fn write(path: &Path) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "x").unwrap();
    }

    fn names(walked: &Walked, root: &Path) -> Vec<String> {
        let root = root.canonicalize().unwrap();
        let mut names: Vec<String> = walked
            .files
            .iter()
            .map(|taken| {
                taken
                    .path
                    .strip_prefix(&root)
                    .unwrap()
                    .display()
                    .to_string()
            })
            .collect();
        names.sort();
        names
    }

    #[test]
    fn a_folder_is_read_to_its_depth_and_no_deeper() {
        let dir = tempfile::tempdir().unwrap();
        let mut deep = dir.path().join("t");
        for level in 1..=10 {
            deep = deep.join(format!("d{level}"));
            write(&deep.join("f.md"));
        }
        let walked = walk(&[Place::Tree(dir.path().join("t"))], LIMITS);
        let found = names(&walked, &dir.path().join("t"));
        assert_eq!(found.len(), 8, "{found:?}");
        assert!(
            found.iter().any(|name| name.ends_with("d8/f.md")),
            "{found:?}"
        );
        assert!(!found.iter().any(|name| name.contains("d9")), "{found:?}");
    }

    #[test]
    fn a_pipe_is_noted_and_never_taken_to_be_read() {
        let dir = tempfile::tempdir().unwrap();
        let tree = dir.path().join("t");
        write(&tree.join("a.md"));
        let pipe = tree.join("p.md");
        let made = std::process::Command::new("mkfifo").arg(&pipe).status();
        assert!(made.unwrap().success());
        let walked = walk(
            &[Place::Tree(tree.clone()), Place::File(pipe.clone())],
            LIMITS,
        );
        assert_eq!(names(&walked, &tree), ["a.md"]);
        assert_eq!(walked.not_files, [pipe.canonicalize().unwrap()], "once");
    }

    #[test]
    fn git_and_node_modules_are_not_read() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["t/.git/hooks/x.sh", "t/node_modules/a/i.js", "t/a/SKILL.md"] {
            write(&dir.path().join(name));
        }
        let walked = walk(&[Place::Tree(dir.path().join("t"))], LIMITS);
        assert_eq!(names(&walked, &dir.path().join("t")), ["a/SKILL.md"]);
    }

    #[test]
    fn a_link_back_up_ends_and_a_file_reached_twice_is_taken_once() {
        let dir = tempfile::tempdir().unwrap();
        let tree = dir.path().join("t");
        write(&tree.join("a/f.md"));
        symlink(&tree, tree.join("a/up")).unwrap();
        symlink(tree.join("a/f.md"), tree.join("same.md")).unwrap();
        let places = [
            Place::Tree(tree.clone()),
            Place::File(tree.join("a/f.md")),
            Place::Tree(tree.join("a")),
        ];
        let walked = walk(&places, LIMITS);
        assert_eq!(names(&walked, &tree), ["a/f.md"]);
        assert!(walked.unreadable.is_empty(), "{:?}", walked.unreadable);
    }

    #[test]
    fn what_is_not_there_is_nothing_and_a_dangling_link_too() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("t")).unwrap();
        symlink(dir.path().join("gone"), dir.path().join("t/x.md")).unwrap();
        let places = [
            Place::File(dir.path().join("CLAUDE.md")),
            Place::Tree(dir.path().join("skills")),
            Place::Tree(dir.path().join("t")),
        ];
        let walked = walk(&places, LIMITS);
        assert!(walked.files.is_empty() && walked.unreadable.is_empty());
    }

    #[test]
    fn a_folder_that_cannot_be_read_is_said_once_however_it_is_reached() {
        let dir = tempfile::tempdir().unwrap();
        let shut = dir.path().join("t/shut");
        write(&shut.join("f.md"));
        symlink(&shut, dir.path().join("t/again")).unwrap();
        fs::set_permissions(&shut, fs::Permissions::from_mode(0o000)).unwrap();
        let places = [Place::Tree(dir.path().join("t")), Place::Tree(shut.clone())];
        let walked = walk(&places, LIMITS);
        fs::set_permissions(&shut, fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(walked.unreadable.len(), 1, "{:?}", walked.unreadable);
        assert!(walked.unreadable[0].0.ends_with("shut"));
    }

    #[test]
    fn it_stops_at_as_many_files_as_it_takes() {
        let dir = tempfile::tempdir().unwrap();
        for n in 0..5 {
            write(&dir.path().join(format!("t/{n}.md")));
        }
        let limits = Limits { depth: 8, files: 3 };
        let walked = walk(&[Place::Tree(dir.path().join("t"))], limits);
        assert_eq!(walked.files.len(), 3);
        assert!(walked.stopped_in.is_some());
        let all = walk(&[Place::Tree(dir.path().join("t"))], LIMITS);
        assert_eq!((all.files.len(), all.stopped_in), (5, None));
    }

    #[test]
    fn a_tree_that_is_a_file_is_that_file() {
        let dir = tempfile::tempdir().unwrap();
        write(&dir.path().join("rules"));
        let walked = walk(&[Place::Tree(dir.path().join("rules"))], LIMITS);
        assert_eq!(walked.files.len(), 1);
        assert!(walked.unreadable.is_empty());
    }

    #[test]
    fn a_link_is_read_as_the_name_it_is_found_by() {
        let dir = tempfile::tempdir().unwrap();
        write(&dir.path().join("blob.png"));
        fs::create_dir_all(dir.path().join("t")).unwrap();
        symlink(dir.path().join("blob.png"), dir.path().join("t/x.md")).unwrap();
        let walked = walk(&[Place::Tree(dir.path().join("t"))], LIMITS);
        assert_eq!(walked.files[0].kind, Kind::Markup, "{:?}", walked.files);
        assert!(walked.files[0].path.ends_with("blob.png"));
    }

    #[test]
    fn text_is_told_by_the_ending_and_a_file_without_one_is_code() {
        assert_eq!(Kind::of(Path::new("a/SKILL.MD")), Kind::Markup);
        assert_eq!(Kind::of(Path::new("bin/run")), Kind::Code);
        assert_eq!(Kind::of(Path::new("x.ps1")), Kind::Code);
        assert_eq!(Kind::of(Path::new("x.png")), Kind::Other);
        let dir = tempfile::tempdir().unwrap();
        write(&dir.path().join("t/logo.png"));
        let walked = walk(&[Place::Tree(dir.path().join("t"))], LIMITS);
        assert_eq!(walked.files.len(), 1);
        assert!(walked.files[0].kind == Kind::Other && walked.files[0].in_tree);
        write(&dir.path().join("CLAUDE.md"));
        let file = walk(&[Place::File(dir.path().join("CLAUDE.md"))], LIMITS);
        assert!(file.files[0].kind == Kind::Markup && !file.files[0].in_tree);
    }
}
