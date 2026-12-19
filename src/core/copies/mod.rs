//! Working copies of a project for an agent nobody wants in the project
//! itself: it works in the copy, and what it changed is looked at and taken
//! by the person, or dropped with the copy.
//!
//! The copy shares nothing with the project: a clone, not a worktree, whose
//! `.git` would be the project's own. What envai knows of it (where it came
//! from, what it held) lies elsewhere, where a confined agent does not reach.

pub mod base;
pub mod holds;
pub mod marks;
pub mod place;
pub mod take;

use std::ffi::OsString;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use super::agent::AgentKind;
use super::fsutil::{private_dir, write_atomic};
use super::git;
use super::paths::Paths;
use super::trash::Trash;
use super::utc;
use base::{Base, Change};

const ABOUT: &str = "about.json";
const STORE: &str = "git";
/// Of a project whose name has nothing to call a copy by.
const NAMELESS: &str = "copy";

/// What envai remembers of a copy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct About {
    /// The project it was made from.
    pub project: PathBuf,
    /// The folder of the project the agent starts in.
    pub inside: PathBuf,
    pub agent: AgentKind,
    /// The profile its agent runs on, by name.
    pub profile: String,
    /// When it was made, in UTC.
    pub made: String,
    /// What it was made from, and what was taken since: git's name of it.
    base: String,
    /// What it held when its changes were last shown to a person.
    #[serde(default)]
    seen: Option<String>,
}

/// What a copy is made of and for.
pub struct Order {
    pub project: PathBuf,
    pub inside: PathBuf,
    pub agent: AgentKind,
    pub profile: String,
}

pub struct Copy {
    pub name: String,
    /// Where the agent works.
    pub work: PathBuf,
    pub about: About,
    kept: PathBuf,
    base: Base,
}

/// What changed in a copy, as it was at one moment: what is shown is what is
/// taken, whatever the agent does meanwhile.
pub struct Changes {
    pub list: Vec<Change>,
    /// New files that are ignored, and so not in the list.
    pub ignored: Vec<PathBuf>,
    /// New repositories of their own, whose files are not in the list.
    pub repositories: Vec<PathBuf>,
    now: String,
}

/// What could not go into a copy.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Left {
    /// Repositories of their own inside the project.
    pub repositories: Vec<PathBuf>,
}

type Env = Vec<(OsString, OsString)>;

/// All the copies.
pub struct Copies {
    work: PathBuf,
    kept: PathBuf,
    env: Env,
}

impl Copies {
    pub fn of(paths: &Paths, env: impl IntoIterator<Item = (OsString, OsString)>) -> Self {
        Self {
            work: paths.copies_dir.clone(),
            kept: paths.copies_kept_dir(),
            env: env.into_iter().collect(),
        }
    }

    /// A new copy, with every file of the project that is not ignored as it
    /// is now, saved changes included. One that fails leaves nothing behind.
    pub fn make(&self, order: Order) -> Result<(Copy, Left)> {
        let name = self.claim(&order.project)?;
        let (work, kept) = (self.work.join(&name), self.kept.join(&name));
        let made = self.fill(name, &work, &kept, order);
        if made.is_err() {
            let _ = fs::remove_dir_all(&work);
            let _ = fs::remove_dir_all(&kept);
        }
        made
    }

    fn fill(&self, name: String, work: &Path, kept: &Path, order: Order) -> Result<(Copy, Left)> {
        let project = &order.project;
        let env = || self.env.iter().cloned();
        git::clone_apart(project, work, env())?;
        let (files, left) = carried(project, work, &git::files(project, env())?)?;
        let base = Base::at(kept.join(STORE), env());
        private_dir(&kept.join(STORE))?;
        base.make(&git::ignored_by_person(project, env()))?;
        let start = work.join(&order.inside);
        fs::create_dir_all(&start)?;
        let about = About {
            base: base.first(work, &files)?,
            project: order.project,
            inside: order.inside,
            agent: order.agent,
            profile: order.profile,
            made: format!("{}Z", utc::written(SystemTime::now())),
            seen: None,
        };
        let copy = Copy {
            name,
            work: work.canonicalize()?,
            about,
            kept: kept.into(),
            base,
        };
        copy.remember()?;
        Ok((copy, left))
    }

    /// A name no other copy has, taken at once by making its folder.
    fn claim(&self, project: &Path) -> Result<String> {
        private_dir(&self.work)?;
        private_dir(&self.kept)?;
        let called = called(project);
        for n in 1.. {
            let name = match n {
                1 => called.clone(),
                n => format!("{called}-{n}"),
            };
            if self.work.join(&name).symlink_metadata().is_ok() {
                continue;
            }
            match fs::create_dir(self.kept.join(&name)) {
                Ok(()) => return Ok(name),
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error).context("cannot keep a copy"),
            }
        }
        unreachable!("there is always a next number")
    }

    /// Every copy, by name. One half made has nothing to say and is left out.
    pub fn list(&self) -> Result<Vec<Copy>> {
        let entries = match fs::read_dir(&self.kept) {
            Ok(entries) => entries,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error).context("cannot read the list of copies"),
        };
        let mut names: Vec<String> = entries
            .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
            .filter(|name| self.kept.join(name).join(ABOUT).is_file())
            .collect();
        names.sort();
        names.iter().map(|name| self.read(name)).collect()
    }

    /// The copy called `name`, or without one the only copy of `project`.
    pub fn one(&self, name: Option<&str>, project: &Path) -> Result<Copy> {
        let mut copies = self.list()?;
        copies.retain(|copy| match name {
            Some(name) => copy.name == name,
            None => copy.about.project == project,
        });
        match (copies.len(), name) {
            (1, _) => Ok(copies.remove(0)),
            (0, Some(name)) => bail!("there is no copy called {name}: see envai copy list"),
            (0, None) => bail!("this project has no copy: make one with envai copy start"),
            _ => {
                let names: Vec<_> = copies.iter().map(|copy| copy.name.as_str()).collect();
                bail!(
                    "this project has several copies, name one: {}",
                    names.join(", ")
                )
            }
        }
    }

    fn read(&self, name: &str) -> Result<Copy> {
        let kept = self.kept.join(name);
        let file = kept.join(ABOUT);
        let cannot = || format!("cannot read {}", file.display());
        let bytes = fs::read(&file).with_context(cannot)?;
        let copies = self.work.canonicalize().unwrap_or(self.work.clone());
        Ok(Copy {
            name: name.into(),
            work: copies.join(name),
            about: serde_json::from_slice(&bytes).with_context(cannot)?,
            base: Base::at(kept.join(STORE), self.env.iter().cloned()),
            kept,
        })
    }
}

impl Copy {
    /// Where the agent starts. An agent may have put a link in the way, and
    /// the next one would then be started, and kept, elsewhere.
    pub fn start(&self) -> Result<PathBuf> {
        let start = self
            .work
            .components()
            .chain(self.about.inside.components())
            .collect::<PathBuf>();
        let is_real = start.canonicalize().is_ok_and(|real| real == start);
        if !self.is_there() || !is_real || !start.is_dir() {
            bail!("the folder of the copy is gone: {}", start.display())
        }
        Ok(start)
    }

    /// Whether its folder is still there, and not a link in its place.
    pub fn is_there(&self) -> bool {
        self.work.symlink_metadata().is_ok_and(|it| it.is_dir())
    }

    pub fn changes(&self) -> Result<Changes> {
        if !self.is_there() {
            bail!(
                "the folder of the copy {name} is gone: {at}. Forget it with envai copy drop {name}",
                name = self.name,
                at = self.work.display()
            )
        }
        let (now, repositories) = self.base.now(&self.work, &self.about.base)?;
        Ok(Changes {
            list: self.base.changes(&self.about.base, &now)?,
            ignored: self.base.ignored(&self.work, &self.about.base)?,
            repositories,
            now,
        })
    }

    pub fn diff(&self, changes: &Changes, paths: &[PathBuf]) -> Result<String> {
        self.base.diff(&self.about.base, &changes.now, paths)
    }

    /// A person was shown all of `changes`.
    pub fn saw(&mut self, changes: &Changes) -> Result<()> {
        self.about.seen = Some(changes.now.clone());
        self.remember()
    }

    /// Whether a person was shown the copy as `changes` has it.
    pub fn is_seen(&self, changes: &Changes) -> bool {
        self.about.seen.as_ref() == Some(&changes.now)
    }

    /// What can be done with each of `changes`, taken together.
    pub fn verdicts(&self, changes: &[&Change]) -> Result<Vec<take::Verdict>> {
        take::verdicts(&self.about.project, &self.base, changes)
    }

    /// Puts `taken` into the project. From then on the copy is compared with
    /// what was taken.
    pub fn take(&mut self, taken: &[Change]) -> Result<()> {
        take::take(&self.about.project, &self.base, taken)?;
        self.about.base = self.base.with(&self.about.base, taken)?;
        self.remember()
    }

    /// Its folder goes to the Trash, and envai forgets it; where the folder
    /// went, if it was there.
    pub fn drop(self, trash: &Trash) -> Result<Option<PathBuf>> {
        let moved = match self.is_there() {
            true => Some(trash.put(&self.work, &self.name)?),
            false => None,
        };
        fs::remove_dir_all(&self.kept)
            .with_context(|| format!("cannot forget {}", self.kept.display()))?;
        Ok(moved)
    }

    fn remember(&self) -> Result<()> {
        let about = serde_json::to_vec_pretty(&self.about)?;
        write_atomic(&self.kept.join(ABOUT), &about)
    }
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

/// Copies `files` of `project` into `work`: which went, and what was left.
/// One deleted since its commit, or no longer there in any other way, is not
/// copied: the copy is the project as it is now.
fn carried(project: &Path, work: &Path, files: &[PathBuf]) -> Result<(Vec<PathBuf>, Left)> {
    let mut went = Vec::new();
    let mut left = Left::default();
    for file in files {
        if place::is_led_out(project, file) {
            continue;
        }
        let from = project.join(file);
        let Ok(found) = from.symlink_metadata() else {
            continue;
        };
        if found.is_dir() {
            left.repositories.push(file.clone());
            continue;
        }
        let to = work.join(file);
        let cannot = || format!("cannot copy {}", from.display());
        if let Some(dir) = to.parent() {
            fs::create_dir_all(dir).with_context(cannot)?;
        }
        if found.is_symlink() {
            let leads = fs::read_link(&from).with_context(cannot)?;
            std::os::unix::fs::symlink(leads, &to).with_context(cannot)?;
        } else if found.is_file() {
            // On a Mac's disk the bytes are shared until one side is written.
            fs::copy(&from, &to).with_context(cannot)?;
        } else {
            continue;
        }
        went.push(file.clone());
    }
    Ok((went, left))
}
