//! Whose word holds on who may be sent which files for the scan's second
//! opinion. A profile's `judge` is for the folders that use it, whichever
//! agent starts there, and for its own files. Of several words on some files
//! the narrowest holds, and where it cannot be told nobody may be sent them.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::agent::AgentKind;
use super::copies::Copies;
use super::paths::Paths;
use super::profile::Profiles;
use super::registry::Registry;
use super::scan::allowed::Allowed;
use super::scan::escaped;
use super::scan::only::Only;
use super::scan::settings::Choice;

mod logins;

use logins::Logins;

/// The place outside every folder, where only a default is found.
const NOWHERE: &str = "/";

/// The agent that reads the files, with its profile.
#[derive(Debug, Clone, Copy)]
pub struct Reader<'a> {
    pub agent: AgentKind,
    pub profile: &'a Path,
}

/// What one profile says of some files.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Word {
    only: Only,
    /// The profile's name.
    of: String,
    /// The folders it says it for: a judge has the login it has there.
    at: Vec<PathBuf>,
}

/// A profile as the words are looked up in.
struct Known {
    agent: AgentKind,
    /// Its real place.
    home: PathBuf,
    name: String,
    only: Option<Only>,
    /// The folders that use it; `NOWHERE` too for a default.
    folders: Vec<PathBuf>,
}

/// The words of all the profiles there are.
pub struct JudgeRules<'a> {
    registry: &'a Registry,
    paths: &'a Paths,
    /// The profile of an agent that the terminal names, as direnv does.
    terminal: &'a dyn Fn(AgentKind) -> Option<PathBuf>,
    known: Vec<Known>,
}

impl<'a> JudgeRules<'a> {
    /// None where no profile says anything.
    pub fn of(
        registry: &'a Registry,
        paths: &'a Paths,
        terminal: &'a dyn Fn(AgentKind) -> Option<PathBuf>,
    ) -> Option<Self> {
        let mut records = registry.nests.values().chain(registry.profiles.values());
        if !records.any(|record| record.config.judge.is_some()) {
            return None;
        }
        let profiles = Profiles::names(registry, paths).list.into_iter();
        let known = profiles.map(|profile| {
            let nowhere = profile.is_default.then(|| NOWHERE.into());
            Known {
                agent: profile.agent,
                home: real(&profile.home),
                name: profile.name,
                only: profile.record.and_then(|record| record.config.judge),
                folders: profile.folders.into_keys().chain(nowhere).collect(),
            }
        });
        Some(Self {
            registry,
            paths,
            terminal,
            known: known.collect(),
        })
    }

    /// Who may be sent all of `files`, which `reader` reads as it starts in
    /// `cwd`, with the folders `projects` it works in besides.
    pub fn at_start(
        &self,
        reader: Reader,
        cwd: &Path,
        projects: &[PathBuf],
        files: &[PathBuf],
    ) -> Allowed {
        let words = self.words_at_start(reader, cwd, projects, files);
        words.map_or_else(Allowed::Nobody, |(here, words)| {
            self.settled(&words, reader, Some(&here))
        })
    }

    /// The folder it starts in, and every word on what it reads there.
    fn words_at_start(
        &self,
        reader: Reader,
        cwd: &Path,
        projects: &[PathBuf],
        files: &[PathBuf],
    ) -> Result<(PathBuf, BTreeSet<Word>), String> {
        let here = self.meant(&real(cwd))?;
        let started = (reader.agent == AgentKind::Claude).then(|| reader.profile.to_path_buf());
        let named = [started, (self.terminal)(AgentKind::Claude)];
        let named = named.into_iter().flatten();
        let mut words: BTreeSet<Word> = named
            .filter_map(|home| self.word_of(&home, vec![here.clone()]))
            .collect();
        words.extend(self.word_in(&here));
        for project in projects {
            words.extend(self.word_in(&self.meant(&real(project))?));
        }
        words.extend(self.words_on(reader, files)?);
        Ok((here, words))
    }

    /// The words on `files` of the folders they lie in. Those of `reader`'s
    /// own profile lie in none: they go by its own word.
    pub fn words_on(&self, reader: Reader, files: &[PathBuf]) -> Result<BTreeSet<Word>, String> {
        let own = real(reader.profile);
        let dirs: BTreeSet<&Path> = files.iter().filter_map(|file| file.parent()).collect();
        let mut words = BTreeSet::new();
        for dir in dirs.into_iter().filter(|dir| !dir.starts_with(&own)) {
            // The innermost: a profile's place may lie in another's.
            let around = self.known.iter().filter(|it| dir.starts_with(&it.home));
            match around.max_by_key(|it| it.home.components().count()) {
                Some(profile) => words.extend(self.words_of(profile)),
                None => words.extend(self.word_in(&self.meant(dir)?)),
            }
        }
        Ok(words)
    }

    /// The words on what `reader` reads wherever it starts: its profile's
    /// own, or for an agent envai keeps no settings for, those of the
    /// folders told to use it.
    pub fn words_for(&self, reader: Reader) -> BTreeSet<Word> {
        let home = real(reader.profile);
        let known = self.known.iter();
        let mut known = known.filter(|it| it.agent == reader.agent && it.home == home);
        known
            .next()
            .map_or_else(BTreeSet::new, |it| self.words_of(it))
    }

    fn words_of(&self, profile: &Known) -> BTreeSet<Word> {
        match profile.agent {
            AgentKind::Claude => Word::by(profile, profile.folders.clone())
                .into_iter()
                .collect(),
            _ => {
                let folders = profile.folders.iter();
                folders.filter_map(|dir| self.word_in(dir)).collect()
            }
        }
    }

    /// What the Claude profile of the folder `dir` says for it.
    fn word_in(&self, dir: &Path) -> Option<Word> {
        let place = self.registry.place(AgentKind::Claude, dir, self.paths)?;
        self.word_of(&place.profile, vec![dir.into()])
    }

    fn word_of(&self, home: &Path, at: Vec<PathBuf>) -> Option<Word> {
        let home = real(home);
        Word::by(self.known.iter().find(|it| it.home == home)?, at)
    }

    /// What `words` leave. `here` is where `reader` starts, if it does.
    pub fn settled(&self, words: &BTreeSet<Word>, reader: Reader, here: Option<&Path>) -> Allowed {
        if let Some(off) = words.iter().find(|word| word.only.choice() == Choice::Off) {
            let of = &off.of;
            return Allowed::Nobody(format!(
                "the profile {of} lets nobody be sent the files here"
            ));
        }
        let Some(first) = words.first() else {
            return Allowed::Anybody;
        };
        if let Some(other) = words.iter().find(|word| word.only != first.only) {
            return Allowed::Nobody(format!(
                "the profile {} lets only {} be sent the files here, and {} only {}",
                first.of, first.only, other.of, other.only
            ));
        }
        match first.only.choice().agent() {
            Some(agent) => {
                let folders = words.iter().flat_map(|word| &word.at);
                let logins = Logins {
                    registry: self.registry,
                    paths: self.paths,
                    terminal: self.terminal,
                    here,
                };
                let reads = (reader.agent == agent).then_some(reader.profile);
                Allowed::Agent(agent, logins.of(agent, folders, reads))
            }
            None => Allowed::Local,
        }
    }

    /// The folder whose word holds in `dir`: in a copy that of its project,
    /// as a copy lies where no folder's word would be asked.
    fn meant(&self, dir: &Path) -> Result<PathBuf, String> {
        let Ok(inside) = dir.strip_prefix(real(&self.paths.copies_dir)) else {
            return Ok(dir.into());
        };
        let mut parts = inside.components();
        let Some(name) = parts.next() else {
            return Ok(dir.into());
        };
        let name = name.as_os_str().to_string_lossy();
        let copy = Copies::of(self.paths, []).one(Some(&name), dir);
        let copy = copy.map_err(|_| {
            let name = escaped(&name);
            format!("envai cannot tell which project the copy {name} is of")
        })?;
        Ok(copy.about.project.join(parts.as_path()))
    }
}

impl Word {
    fn by(profile: &Known, at: Vec<PathBuf>) -> Option<Self> {
        Some(Self {
            only: profile.only?,
            of: escaped(&profile.name),
            at,
        })
    }
}

fn real(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.into())
}

#[cfg(test)]
mod tests;
