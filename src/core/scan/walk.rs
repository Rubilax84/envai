//! The files the places hold. A folder is read all the way down, without
//! `.git` and `node_modules` (which are said); each place up to as many
//! files and folders as are taken from one, where it stops (which is said)
//! and the next place is read. Links are followed, but no file or folder is
//! taken twice, so a link back up ends the walk instead of looping. What is
//! not there is no file; what is there and cannot be read is said. The
//! folders that hold a plugin's manifest are noted by the name they are met
//! by, and each link by what it leads to: a file is read by all its names.

mod together;

use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use super::manifest;
use super::names::{self, Link, Names};
use super::places::Place;
pub use together::Together;

/// How many files and folders are taken from one place at most.
pub const FILES: usize = 20_000;
/// What an agent reads as a page of text, where an HTML comment is hidden.
const MARKUP: [&str; 4] = ["md", "mdx", "markdown", "txt"];
/// What else it reads as text: scripts a skill carries, settings, and a
/// file without an ending.
const CODE: [&str; 17] = [
    "sh", "bash", "zsh", "fish", "py", "js", "mjs", "cjs", "ts", "rb", "pl", "ps1", "json", "toml",
    "yaml", "yml", "",
];

/// How a file is read, by its name; of several names, by the one that has
/// most of it read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// Only looked at for a program, in a folder.
    Other,
    Code,
    Markup,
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

/// Whether a folder of this name is not gone into.
pub fn skips(name: &OsStr) -> bool {
    SKIPPED.iter().any(|skipped| name == *skipped)
}

/// How far a walk goes.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// Files and folders taken from one place.
    pub files: usize,
}

pub const LIMITS: Limits = Limits { files: FILES };

/// A file found, by its real path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Taken {
    pub path: PathBuf,
    /// The other names it is found by.
    pub named: names::Named,
    /// Found in a folder: a program there is a finding.
    pub in_tree: bool,
}

impl Taken {
    /// Found by its real path alone.
    pub fn alone(path: PathBuf, in_tree: bool) -> Self {
        let named = names::Named::default();
        Self {
            path,
            named,
            in_tree,
        }
    }

    /// Every name it is read by, its real path first.
    pub fn names(&self) -> impl Iterator<Item = &Path> {
        let others = self.named.names.iter().map(PathBuf::as_path);
        std::iter::once(self.path.as_path()).chain(others)
    }

    pub fn kind(&self) -> Kind {
        self.names().map(Kind::of).max().unwrap_or(Kind::Other)
    }

    /// Whether its text is read as a page, where a name says it is one, and
    /// as no page, where one does not: some rules read only one of the two.
    pub fn as_pages(&self) -> Vec<bool> {
        let page = |name: &Path| Kind::of(name) == Kind::Markup;
        let ways = [true, false].into_iter();
        ways.filter(|way| self.names().any(|name| page(name) == *way))
            .collect()
    }
}

/// What the walk found.
#[derive(Debug, Default)]
pub struct Walked {
    pub files: Vec<Taken>,
    /// What is there and could not be read, and why.
    pub unreadable: Vec<(PathBuf, String)>,
    /// What is named as a file and is none: a pipe, a socket or a device.
    pub not_files: Vec<PathBuf>,
    /// The places it stopped in, having taken as many as it takes from one.
    pub stopped: Vec<PathBuf>,
    /// The folders of packages or history it did not go into.
    pub skipped: Vec<PathBuf>,
    /// The folders of a plugin's manifest, each in the folder it, or a link
    /// to it, stands in.
    pub plugins: Vec<PathBuf>,
    /// The links it met, by what they lead to.
    pub names: Names,
}

pub fn walk(places: &[Place], together: &mut Together, limits: Limits) -> Walked {
    let mut walker = Walker {
        limits,
        seen: HashSet::new(),
        alone: HashMap::new(),
        walked: Walked::default(),
        here: 0,
        stopped: false,
    };
    for place in places {
        walker.here = 0;
        walker.stopped = false;
        let root = match place {
            Place::File(path) => {
                walker.file(path);
                path
            }
            Place::Tree(root) => {
                walker.tree(root);
                root
            }
        };
        if walker.stopped {
            walker.walked.stopped.push(root.clone());
        }
    }
    walker.together(together);
    walker.walked
}

struct Walker {
    limits: Limits,
    /// Real paths of the files and folders taken.
    seen: HashSet<PathBuf>,
    /// Which of the files taken were named by themselves, in no folder yet.
    alone: HashMap<PathBuf, usize>,
    walked: Walked,
    /// Files and folders taken from the place read now.
    here: usize,
    /// The place read now holds more than are taken from one.
    stopped: bool,
}

impl Walker {
    /// Those that count together: past the limit each plugin with more is
    /// told of, itself.
    fn together(&mut self, all: &mut Together) {
        self.here = all.taken;
        for (plugin, part) in all.take() {
            self.stopped = false;
            self.tree(&part);
            if self.stopped && self.walked.stopped.last() != Some(&plugin) {
                self.walked.stopped.push(plugin);
            }
        }
        all.taken = self.here;
    }

    fn file(&mut self, path: &Path) {
        if let Some(found) = self.found(path) {
            if found.is_dir() {
                return self.tree(path);
            }
            let folder = path.parent();
            let named = folder.and_then(Path::file_name);
            if let Some(folder) = folder.filter(|_| named.is_some_and(manifest::holds)) {
                self.walked.plugins.push(folder.to_path_buf());
            }
            if let Some(real) = self.real(path) {
                self.link(names::link_at(path, &real));
                self.take_file(real, found.file_type(), false);
            }
        }
    }

    fn link(&mut self, link: Option<Link>) {
        if let Some((name, real)) = link {
            self.walked.names.note(name, &real);
        }
    }

    /// A regular file taken; anything else named as one (a pipe, a socket, a
    /// device) only noted, never to be opened. Both count.
    fn take_file(&mut self, real: PathBuf, kind: fs::FileType, in_tree: bool) {
        match kind.is_file() {
            true => self.take(real, in_tree),
            false if self.is_next(&real) => self.walked.not_files.push(real),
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
        self.link(names::link_at(root, &real));
        if !found.is_dir() {
            return self.take_file(real, found.file_type(), true);
        }
        let mut folders = vec![(root.to_path_buf(), real)];
        while let Some((dir, real_dir)) = folders.pop() {
            if self.stopped {
                return;
            }
            if !self.seen.insert(real_dir.clone()) {
                continue;
            }
            if !self.counted() {
                return;
            }
            match fs::read_dir(&dir) {
                Ok(entries) => {
                    folders.extend(entries.filter_map(|entry| self.entry(entry, &real_dir)));
                }
                Err(error) => self.unreadable(&real_dir, &error),
            }
        }
    }

    /// What a folder holds, taken or noted; a folder to go into, by its name
    /// and by its real path.
    fn entry(
        &mut self,
        entry: io::Result<fs::DirEntry>,
        real_dir: &Path,
    ) -> Option<(PathBuf, PathBuf)> {
        let found = entry.and_then(|entry| Ok((entry.path(), entry.file_type()?)));
        let (path, kind) = match found {
            Ok(found) => found,
            Err(error) => {
                self.unreadable(real_dir, &error);
                return None;
            }
        };
        let name = path.file_name()?;
        if skips(name) {
            self.walked.skipped.push(real_dir.join(name));
            return None;
        }
        let (kind, real) = match kind.is_symlink() {
            false => (kind, real_dir.join(name)),
            true => {
                // By its real place, as all that is told of a file is.
                let at = real_dir.join(name);
                let found = self.found(&at)?;
                let real = self.real(&at)?;
                self.walked.names.note(at, &real);
                (found.file_type(), real)
            }
        };
        if !kind.is_dir() {
            self.take_file(real, kind, true);
            return None;
        }
        if manifest::holds(name) {
            self.walked.plugins.push(real_dir.join(name));
        }
        Some((path, real))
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

    fn take(&mut self, real: PathBuf, in_tree: bool) {
        if self.is_next(&real) {
            if !in_tree {
                self.alone.insert(real.clone(), self.walked.files.len());
            }
            self.walked.files.push(Taken::alone(real, in_tree));
        } else if in_tree && let Some(at) = self.alone.remove(&real) {
            self.walked.files[at].in_tree = true;
        }
    }

    /// Whether `real` was not met before and there is room for it.
    fn is_next(&mut self, real: &Path) -> bool {
        !self.seen.contains(real) && self.counted() && self.seen.insert(real.to_path_buf())
    }

    /// One more file or folder taken from the place, where there is room.
    fn counted(&mut self) -> bool {
        if self.here >= self.limits.files {
            self.stopped = true;
            return false;
        }
        self.here += 1;
        true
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

    fn walk(places: &[Place], limits: Limits) -> Walked {
        super::walk(places, &mut Together::default(), limits)
    }

    /// How the first file found is read, by all its names.
    fn kind(walked: &Walked) -> Kind {
        let mut names = Names::default();
        for (link, real) in walked.names.leading_to(Path::new("/")) {
            names.note(link.to_path_buf(), real);
        }
        let mut file = walked.files[0].clone();
        file.named = names.of(&file.path, 0);
        file.kind()
    }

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
    fn a_folder_is_read_all_the_way_down() {
        let dir = tempfile::tempdir().unwrap();
        let mut deep = dir.path().join("t");
        for level in 1..=12 {
            deep = deep.join(format!("d{level}"));
            write(&deep.join("f.md"));
        }
        let walked = walk(&[Place::Tree(dir.path().join("t"))], LIMITS);
        let found = names(&walked, &dir.path().join("t"));
        assert_eq!(found.len(), 12, "{found:?}");
        assert!(walked.stopped.is_empty());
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
    fn a_pipe_a_socket_and_a_link_to_one_in_a_folder_are_noted_and_counted() {
        let dir = tempfile::tempdir().unwrap();
        let (tree, aside) = (dir.path().join("t"), dir.path().join("aside"));
        write(&tree.join("a.md"));
        fs::create_dir_all(&aside).unwrap();
        let pipes = [tree.join("p.md"), aside.join("far.md")];
        for pipe in &pipes {
            let made = std::process::Command::new("mkfifo").arg(pipe).status();
            assert!(made.unwrap().success());
        }
        let socket = tree.join("s");
        let _listens = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        symlink(&pipes[1], tree.join("link.md")).unwrap();
        symlink(&pipes[0], tree.join("near.md")).unwrap();
        symlink(tree.join("gone"), tree.join("dangling.md")).unwrap();
        let places = [Place::Tree(tree.clone())];
        let mut walked = walk(&places, LIMITS);
        walked.not_files.sort();
        let mut wanted = [&pipes[0], &pipes[1], &socket].map(|it| it.canonicalize().unwrap());
        wanted.sort();
        assert_eq!(walked.not_files, wanted, "each once, by its real path");
        assert_eq!(names(&walked, &tree), ["a.md"]);
        assert!(walked.unreadable.is_empty(), "{:?}", walked.unreadable);
        assert!(walked.stopped.is_empty());
        let few = walk(&places, Limits { files: 3 });
        assert_eq!(few.files.len() + few.not_files.len(), 2, "and the folder");
        assert_eq!(few.stopped, [tree]);
    }

    #[test]
    fn git_and_node_modules_are_not_read() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["t/.git/hooks/x.sh", "t/node_modules/a/i.js", "t/a/SKILL.md"] {
            write(&dir.path().join(name));
        }
        let walked = walk(&[Place::Tree(dir.path().join("t"))], LIMITS);
        assert_eq!(names(&walked, &dir.path().join("t")), ["a/SKILL.md"]);
        let root = dir.path().canonicalize().unwrap();
        let mut skipped = walked.skipped.clone();
        skipped.sort();
        assert_eq!(skipped, [root.join("t/.git"), root.join("t/node_modules")]);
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
    fn it_stops_in_a_place_at_as_many_as_it_takes_and_reads_the_next() {
        let dir = tempfile::tempdir().unwrap();
        for n in 0..5 {
            write(&dir.path().join(format!("t/{n}.md")));
        }
        write(&dir.path().join("u/a.md"));
        write(&dir.path().join("CLAUDE.md"));
        let places = [
            Place::Tree(dir.path().join("t")),
            Place::Tree(dir.path().join("u")),
            Place::File(dir.path().join("CLAUDE.md")),
        ];
        let limits = Limits { files: 3 };
        let walked = walk(&places, limits);
        assert_eq!(
            walked.stopped,
            [dir.path().join("t")],
            "the place, not a file in it"
        );
        let root = dir.path().canonicalize().unwrap();
        let taken: Vec<_> = walked.files.iter().map(|f| f.path.clone()).collect();
        assert_eq!(
            taken.len(),
            4,
            "the folder and two files of t, then u and CLAUDE.md"
        );
        assert!(taken.contains(&root.join("u/a.md")), "{taken:?}");
        assert!(taken.contains(&root.join("CLAUDE.md")), "{taken:?}");
        let deep = tempfile::tempdir().unwrap();
        let mut folder = deep.path().join("t");
        for level in 0..5 {
            folder = folder.join(format!("d{level}"));
        }
        fs::create_dir_all(&folder).unwrap();
        let folders = walk(&[Place::Tree(deep.path().join("t"))], limits);
        assert_eq!(folders.stopped.len(), 1, "folders count too");
        let all = walk(&places, LIMITS);
        assert_eq!((all.files.len(), all.stopped.len()), (7, 0));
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
        assert_eq!(kind(&walked), Kind::Markup, "{:?}", walked.files);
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
        assert!(kind(&walked) == Kind::Other && walked.files[0].in_tree);
        write(&dir.path().join("CLAUDE.md"));
        let file = walk(&[Place::File(dir.path().join("CLAUDE.md"))], LIMITS);
        assert!(kind(&file) == Kind::Markup && !file.files[0].in_tree);
    }

    #[test]
    fn every_link_is_noted_and_a_file_named_alone_is_in_the_folder_it_is_found_in() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        write(&root.join("real/a.txt"));
        write(&root.join("b.txt"));
        fs::create_dir_all(root.join("t")).unwrap();
        for (link, to) in [("t/dir", "real"), ("t/x.md", "real/a.txt"), ("l", "b.txt")] {
            symlink(root.join(to), root.join(link)).unwrap();
        }
        let file = Place::File(root.join("real/a.txt"));
        let tree = Place::Tree(root.join("t"));
        for places in [[file.clone(), tree.clone()], [tree, file.clone()]] {
            let walked = walk(&places, LIMITS);
            assert_eq!(walked.files.len(), 1, "once");
            assert!(walked.files[0].in_tree, "whichever was first");
            let links = walked.names.leading_to(Path::new("/")).len();
            assert_eq!(links, 2, "the folder's and the file's");
        }
        assert!(!walk(&[file.clone(), file], LIMITS).files[0].in_tree);
        let alone = walk(&[Place::File(root.join("l"))], LIMITS);
        let link = (root.join("l"), root.join("b.txt"));
        let noted = alone.names.leading_to(Path::new("/"));
        assert_eq!(noted, [(link.0.as_path(), link.1.as_path())]);
    }

    #[test]
    fn a_folder_named_by_a_link_has_it_noted() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        write(&root.join("real/a.md"));
        symlink(root.join("real"), root.join("l")).unwrap();
        let walked = walk(&[Place::Tree(root.join("l"))], LIMITS);
        let (link, real) = (root.join("l"), root.join("real"));
        let noted = walked.names.leading_to(Path::new("/"));
        assert_eq!(noted, [(link.as_path(), real.as_path())]);
    }

    #[test]
    fn a_link_that_leads_nowhere_is_told_by_its_real_place() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        fs::create_dir(root.join("real")).unwrap();
        symlink(root.join("real/round"), root.join("real/round")).unwrap();
        symlink(root.join("real"), root.join("l")).unwrap();
        let walked = walk(&[Place::Tree(root.join("l"))], LIMITS);
        let told: Vec<&PathBuf> = walked.unreadable.iter().map(|(path, _)| path).collect();
        assert_eq!(told, [&root.join("real/round")]);
    }

    #[test]
    fn a_file_is_read_as_a_page_as_no_page_or_as_both_by_its_names() {
        let ways = |names: &[&str]| {
            let mut taken = Taken::alone(names[0].into(), false);
            taken.named.names = names[1..].iter().map(PathBuf::from).collect();
            taken.as_pages()
        };
        assert_eq!(ways(&["a.md", "b.txt"]), [true]);
        assert_eq!(ways(&["a.sh", "b"]), [false]);
        for both in [["a.md", "b.sh"], ["b.sh", "a.md"]] {
            assert_eq!(ways(&both), [true, false]);
        }
    }
}
