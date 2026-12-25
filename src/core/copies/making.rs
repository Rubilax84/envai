//! The name of a new copy, and what tells a copy still being made from one
//! whose making was stopped half way.
//!
//! While a copy is made, a file beside its record's folder is held locked.
//! The git that writes the clone holds it too, as it may go on writing after
//! envai is killed. The system lets go of the lock however they end, so where
//! the file is there and free, nobody makes that copy any more: what is there
//! of it was made by envai, was never given to an agent, and is taken away. A folder
//! with no such file may be somebody's, and is only told of.

use std::fs::{self, File, TryLockError};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::process::Stdio;

use anyhow::{Context, Error, Result};

use super::record::{self, Record};
use crate::core::fsutil::{lock_file, private_dir};

/// No copy is called so: none has a name that starts with a dot.
const MARK: &str = ".making-";
/// Of a project whose name has nothing to call a copy by.
const NAMELESS: &str = "copy";

/// Where copies lie, and where what envai knows of them does.
pub(super) struct Shelves {
    pub work: PathBuf,
    pub kept: PathBuf,
}

/// What earlier starts left behind.
#[derive(Debug, Default)]
pub struct Tidied {
    /// Copies left half made, by name: gone now.
    pub removed: Vec<String>,
    /// Those that could not be taken away, each with why.
    pub stuck: Vec<(String, Error)>,
    /// Folders that are no copy envai knows of: left as they are.
    pub strays: Vec<PathBuf>,
}

/// A name taken for a copy being made. Unless it is `done`, the next `tidy`
/// takes away what was made under it.
pub(super) struct Making {
    pub name: String,
    mark: PathBuf,
    held: File,
}

impl Making {
    /// The lock, for a program that makes the copy: as long as one that was
    /// given it as a file of its own runs, the copy is being made.
    pub fn held(&self) -> io::Result<Stdio> {
        self.held.try_clone().map(Stdio::from)
    }

    /// Nothing is left to be taken away: the copy is whole, or it is gone.
    pub fn done(self) {
        // One that stays is taken for a stopped making, which finds a record
        // or no folder, and only takes the file itself away.
        let _ = fs::remove_file(&self.mark);
    }
}

impl Shelves {
    pub fn record(&self, name: &str) -> Record {
        Record::at(self.kept.join(name))
    }

    /// A name no other copy has, held from now on.
    pub fn claim(&self, project: &Path) -> Result<Making> {
        private_dir(&self.work)?;
        private_dir(&self.kept)?;
        let _all = record::lock_all(&self.kept)?;
        let name = self.free_name(project);
        let mark = self.mark(&name);
        let held = lock_file(&mark)
            .and_then(|file| file.lock().map(|()| file))
            .with_context(|| format!("cannot hold {}", mark.display()))?;
        let made = fs::create_dir(self.kept.join(&name)).context("cannot keep a copy");
        let making = Making { name, mark, held };
        if let Err(error) = made {
            // The name may be another's by now, who is to lose nothing.
            making.done();
            return Err(error);
        }
        Ok(making)
    }

    /// The first name for a copy of `project` that no other has now.
    pub fn free_name(&self, project: &Path) -> String {
        let called = called(project);
        let numbered = (2..).map(|n| format!("{called}-{n}"));
        let mut names = [called.clone()].into_iter().chain(numbered);
        let is_free = |name: &String| {
            // A mark may still be held where the folders are gone already.
            let places = [self.work.join(name), self.kept.join(name), self.mark(name)];
            !places.iter().any(|at| is_taken(at))
        };
        names.find(is_free).expect("there is always a next number")
    }

    /// Takes away what is there of the copy `name`, its record last: as long
    /// as that is there, the name is taken.
    pub fn clear(&self, name: &str) -> Result<()> {
        for dir in [self.work.join(name), self.kept.join(name)] {
            match fs::remove_dir_all(&dir) {
                Err(error) if error.kind() != ErrorKind::NotFound => {
                    return Err(error).with_context(|| format!("cannot remove {}", dir.display()));
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Takes away the copies nobody makes any more, and tells of folders
    /// that are none.
    pub fn tidy(&self) -> Result<Tidied> {
        let mut tidied = Tidied::default();
        if !self.kept.is_dir() {
            return Ok(tidied);
        }
        // Nobody claims a name meanwhile.
        let _all = record::lock_all(&self.kept)?;
        for name in names_in(&self.kept)? {
            let Some(name) = name.strip_prefix(MARK).filter(|it| is_a_name(it)) else {
                continue;
            };
            match self.take_away(name) {
                Ok(true) => tidied.removed.push(name.into()),
                Ok(false) => {}
                Err(error) => tidied.stuck.push((name.into(), error)),
            }
        }
        tidied.strays = self.strays()?;
        Ok(tidied)
    }

    /// Whether there was something of a copy `name` nobody makes any more.
    fn take_away(&self, name: &str) -> Result<bool> {
        let mark = self.mark(name);
        let cannot = || format!("cannot read {}", mark.display());
        let held = lock_file(&mark).with_context(cannot)?;
        match held.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => return Ok(false),
            Err(TryLockError::Error(error)) => return Err(error).with_context(cannot),
        }
        let was_there = is_taken(&self.work.join(name)) || is_taken(&self.kept.join(name));
        let is_half = was_there && !self.record(name).is_there();
        if is_half {
            self.clear(name)?;
        }
        fs::remove_file(&mark).with_context(|| format!("cannot remove {}", mark.display()))?;
        Ok(is_half)
    }

    /// Folders where copies lie that no record and no mark tells of.
    pub fn strays(&self) -> Result<Vec<PathBuf>> {
        let mut strays = Vec::new();
        for shelf in [&self.work, &self.kept] {
            for name in names_in(shelf)? {
                let dir = shelf.join(&name);
                let is_known = self.record(&name).is_there() || is_taken(&self.mark(&name));
                let is_dir = dir.symlink_metadata().is_ok_and(|it| it.is_dir());
                if is_dir && !is_known && !name.starts_with('.') {
                    strays.push(dir);
                }
            }
        }
        Ok(strays)
    }

    fn mark(&self, name: &str) -> PathBuf {
        self.kept.join(format!("{MARK}{name}"))
    }
}

/// Something is there, or it cannot be told.
fn is_taken(path: &Path) -> bool {
    !path
        .symlink_metadata()
        .is_err_and(|error| error.kind() == ErrorKind::NotFound)
}

/// What lies in `dir`, by name; nothing where there is no `dir`.
pub(super) fn names_in(dir: &Path) -> Result<Vec<String>> {
    let listed = || -> io::Result<Vec<String>> {
        let entries = match fs::read_dir(dir) {
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            entries => entries?,
        };
        let names = entries.filter_map(|entry| entry.ok()?.file_name().into_string().ok());
        let mut names: Vec<String> = names.collect();
        names.sort();
        Ok(names)
    };
    listed().context("cannot read the list of copies")
}

/// Whether envai could have called a copy so: a plain name, never a path.
fn is_a_name(name: &str) -> bool {
    called(Path::new(name)) == name
}

/// A name for a copy that can be typed, after the project's folder.
fn called(project: &Path) -> String {
    let name = project.file_name().unwrap_or_default().to_string_lossy();
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.';
    let name: String = name
        .chars()
        .map(|c| if plain(c) { c } else { '-' })
        .collect();
    let name = name.trim_matches(['-', '.']);
    match name.is_empty() {
        true => NAMELESS.into(),
        false => name.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Here {
        _dir: tempfile::TempDir,
        shelves: Shelves,
    }

    impl Here {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let shelves = Shelves {
                work: dir.path().join("work"),
                kept: dir.path().join("kept"),
            };
            Self { _dir: dir, shelves }
        }

        /// A making stopped with some of the copy there.
        fn stopped(&self) -> String {
            let making = self.shelves.claim(Path::new("/p/app")).unwrap();
            let git = self.shelves.work.join(&making.name).join(".git");
            fs::create_dir_all(git).unwrap();
            let name = making.name.clone();
            drop(making);
            self.let_go(&name);
            name
        }

        /// What the end of envai does. A program another test starts just
        /// now may hold the lock too, until it is itself.
        fn let_go(&self, name: &str) {
            let mark = File::open(self.shelves.mark(name)).unwrap();
            mark.lock().unwrap();
            mark.unlock().unwrap();
        }

        fn has(&self, name: &str) -> [bool; 3] {
            let Shelves { work, kept } = &self.shelves;
            [work.join(name), kept.join(name), self.shelves.mark(name)].map(|it| it.exists())
        }
    }

    #[test]
    fn a_stopped_making_is_taken_away_and_its_name_is_free_again() {
        let here = Here::new();
        assert!(here.shelves.tidy().unwrap().removed.is_empty(), "no folder");
        let name = here.stopped();
        assert_eq!(here.has(&name), [true; 3]);
        let tidied = here.shelves.tidy().unwrap();
        assert_eq!(tidied.removed, vec![name.clone()]);
        assert!(tidied.stuck.is_empty() && tidied.strays.is_empty());
        assert_eq!(here.has(&name), [false; 3]);
        assert!(here.shelves.tidy().unwrap().removed.is_empty());
        assert_eq!(here.shelves.claim(Path::new("/p/app")).unwrap().name, name);
    }

    #[test]
    fn one_still_being_made_is_left_alone_and_told_of_by_nobody() {
        let here = Here::new();
        let making = here.shelves.claim(Path::new("/p/app")).unwrap();
        fs::create_dir(here.shelves.work.join("app")).unwrap();
        let tidied = here.shelves.tidy().unwrap();
        assert!(tidied.removed.is_empty() && tidied.stuck.is_empty());
        assert!(tidied.strays.is_empty());
        assert_eq!(here.has("app"), [true; 3]);
        let second = here.shelves.claim(Path::new("/p/app")).unwrap();
        assert_eq!(second.name, "app-2");
        making.done();
        assert_eq!(here.has("app"), [true, true, false]);
    }

    #[test]
    fn a_name_is_taken_by_a_folder_on_either_side_or_by_a_mark_alone() {
        let here = Here::new();
        let Shelves { work, kept } = &here.shelves;
        let claimed = || here.shelves.claim(Path::new("/p/app")).unwrap().name;
        for dir in [work, kept] {
            fs::create_dir_all(dir).unwrap();
        }
        let held = File::create(here.shelves.mark("app")).unwrap();
        held.lock().unwrap();
        fs::create_dir(work.join("app-2")).unwrap();
        fs::create_dir(kept.join("app-3")).unwrap();
        assert_eq!(claimed(), "app-4");
    }

    #[test]
    fn one_a_git_still_writes_into_is_left_until_that_git_has_ended() {
        let here = Here::new();
        let making = here.shelves.claim(Path::new("/p/app")).unwrap();
        let mut git = std::process::Command::new("sleep")
            .arg("60")
            .stdin(making.held().unwrap())
            .spawn()
            .unwrap();
        // As where envai is killed.
        drop(making);
        let meanwhile = here.shelves.tidy().unwrap();
        git.kill().unwrap();
        git.wait().unwrap();
        here.let_go("app");
        assert!(meanwhile.removed.is_empty(), "{meanwhile:?}");
        assert_eq!(here.shelves.tidy().unwrap().removed, ["app"]);
    }

    #[test]
    fn a_whole_copy_whose_mark_stayed_loses_only_the_mark() {
        let here = Here::new();
        let name = here.stopped();
        let record = here.shelves.kept.join(&name).join("about.json");
        fs::write(record, "{}").unwrap();
        let tidied = here.shelves.tidy().unwrap();
        assert!(tidied.removed.is_empty() && tidied.strays.is_empty());
        assert_eq!(here.has(&name), [true, true, false]);
    }

    #[test]
    fn folders_with_no_mark_are_kept_and_told_of() {
        let here = Here::new();
        here.shelves.claim(Path::new("/p/app")).unwrap().done();
        let Shelves { work, kept } = &here.shelves;
        fs::create_dir(work.join("mine")).unwrap();
        fs::create_dir(work.join(".hidden")).unwrap();
        fs::write(work.join("file"), "").unwrap();
        let tidied = here.shelves.tidy().unwrap();
        assert_eq!(tidied.strays, [work.join("mine"), kept.join("app")]);
        assert!(tidied.removed.is_empty());
        assert!(work.join("mine").exists() && kept.join("app").exists());
    }

    #[test]
    fn one_that_cannot_be_taken_away_is_told_of_and_goes_the_next_time() {
        use std::os::unix::fs::PermissionsExt;
        let here = Here::new();
        let name = here.stopped();
        let shut = here.shelves.work.join(&name);
        let mode = |mode| fs::set_permissions(&shut, fs::Permissions::from_mode(mode)).unwrap();
        mode(0o500);
        let tidied = here.shelves.tidy().unwrap();
        mode(0o700);
        assert_eq!(tidied.stuck[0].0, name);
        assert!(tidied.removed.is_empty());
        assert_eq!(here.has(&name), [true; 3], "still marked");
        here.let_go(&name);
        assert_eq!(here.shelves.tidy().unwrap().removed, [name]);
    }

    #[test]
    fn a_mark_that_names_a_path_or_no_copy_takes_nothing_away() {
        let here = Here::new();
        here.shelves.claim(Path::new("/p/app")).unwrap().done();
        for name in ["", ".", "..", ".git", "-a", "a b"] {
            fs::write(here.shelves.mark(name), "").unwrap();
        }
        let tidied = here.shelves.tidy().unwrap();
        assert!(tidied.removed.is_empty() && tidied.stuck.is_empty());
        assert!(here.shelves.work.is_dir() && here.shelves.kept.is_dir());
    }

    #[test]
    fn a_link_in_the_place_of_a_stopped_copy_goes_and_what_it_leads_to_stays() {
        let here = Here::new();
        let name = here.shelves.claim(Path::new("/p/app")).unwrap().name;
        here.let_go(&name);
        let far = here._dir.path().join("far");
        fs::create_dir(&far).unwrap();
        fs::write(far.join("mine"), "").unwrap();
        std::os::unix::fs::symlink(&far, here.shelves.work.join(&name)).unwrap();
        assert_eq!(here.shelves.tidy().unwrap().removed, vec![name.clone()]);
        assert_eq!(here.has(&name), [false; 3]);
        assert!(far.join("mine").exists());
    }

    #[test]
    fn a_name_is_taken_from_the_project_and_can_be_typed() {
        for (project, name) in [
            ("/p/app", "app"),
            ("/p/my app", "my-app"),
            ("/p/.dots.", "dots"),
            ("/p/...", "copy"),
            ("/", "copy"),
        ] {
            assert_eq!(called(Path::new(project)), name);
        }
        assert!(is_a_name("app-2") && !is_a_name("../app"));
    }
}
