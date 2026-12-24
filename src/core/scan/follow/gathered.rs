//! What the commands and the mentions of one file lead to, gathered as they
//! are read. Each file is kept once, and what cannot be read is put into
//! words only where it is told of: a hostile file has as many of both as it
//! has lines.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use super::super::HITS;
use super::super::checks::Hit;
use super::super::disk::{Disk, Is};
use super::super::named::{self, At, Bases, Named};
use super::super::names::Link;
use super::super::once::Once;
use super::super::rules::{Rule, SECRET_FILE, SECRET_IMPORT, SECRET_NEAR};
use super::super::secrets::{Secret, secret, sensitive};
use super::{Followed, Lead};

#[derive(Default)]
pub struct Gathered<'t> {
    /// The commands read, in order.
    commands: Vec<&'t str>,
    server_scripts: Once<PathBuf>,
    leads: Once<Lead>,
    links: Once<Link>,
    unread: Vec<Unread>,
    /// The rule each file named must not be read by, if any.
    secrets: HashMap<PathBuf, Option<&'static Rule>>,
    /// Not all its commands were read: one holds others deeper than are
    /// read, or there are more.
    deep: bool,
}

/// What one of the commands runs that cannot be read, as written.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Unread {
    word: String,
    /// The place of the command among those read.
    command: usize,
}

impl Unread {
    /// Named by a path from the file's own folder.
    fn is_from_here(&self) -> bool {
        named::is_relative(&self.word)
    }
}

impl<'t> Gathered<'t> {
    /// What `command` names, and what it runs that cannot be read. The
    /// files it runs that may be read.
    pub fn command(&mut self, command: &'t str, at: &At) -> Vec<PathBuf> {
        let mut named = named::named(command, at);
        let unread = std::mem::take(&mut named.unread).into_iter();
        let place = self.commands.len();
        self.unread.extend(unread.map(|word| Unread {
            word,
            command: place,
        }));
        self.commands.push(command);
        self.add(named, at)
    }

    /// The file has more commands than were read.
    pub fn cut(&mut self) {
        self.deep = true;
    }

    /// The commands that start servers.
    pub fn servers(&mut self, commands: &'t [String], at: &At) {
        for command in commands {
            let scripts = self.command(command, at);
            self.server_scripts.extend(scripts);
        }
    }

    /// What is named, each a real path; a secret is blocked: a danger,
    /// but for an `.env` of the project or the profile, a caution. The
    /// files that run and may be read.
    pub fn add(&mut self, named: Named, at: &At) -> Vec<PathBuf> {
        self.links.extend(named.links);
        self.deep |= named.deep;
        let mut run = Vec::new();
        for (path, runs) in named.files {
            let blocked = self.secret(&path, at);
            if runs && blocked.is_none() {
                run.push(path.clone());
            }
            self.leads.push(Lead {
                script: named.scripts.of(&path).filter(|_| blocked.is_none()),
                path,
                imports: false,
                runs,
                blocked,
            });
        }
        run
    }

    fn secret(&mut self, path: &Path, at: &At) -> Option<&'static Rule> {
        if let Some(known) = self.secrets.get(path) {
            return *known;
        }
        let rule = secret(path, &at.bases.home).map(|secret| match secret {
            Secret::Env if inside(path, at) => &SECRET_NEAR,
            _ => &SECRET_FILE,
        });
        self.secrets.insert(path.to_path_buf(), rule);
        rule
    }

    /// The files the file at `at` imports by these `names`, or, where not
    /// `imports`, names to be read as instructions: relative to it, or to
    /// the home folder from `~/`. A secret, or a file outside the project
    /// and the profile, is blocked: never read.
    pub fn instructions(&mut self, names: &[String], imports: bool, at: &At) {
        let dir = at.file.parent().unwrap_or(Path::new("/"));
        for named in names {
            let target = resolved(named, dir, at.bases);
            let found = at.disk.at(&target).filter(|found| found.is == Is::File);
            let Some(found) = found else {
                continue;
            };
            let home = &at.bases.home;
            let secret = sensitive(&target, home) || sensitive(&found.real, home);
            let blocked = !inside(&found.real, at) || secret;
            self.links.extend(found.link.clone());
            self.leads.push(Lead {
                path: found.real.clone(),
                imports,
                runs: false,
                script: None,
                blocked: blocked.then_some(&SECRET_IMPORT),
            });
        }
    }

    /// Adds what the same text leads to from another folder, each once. A
    /// path from the file's own folder is unread only where it is in none:
    /// one folder is the one it is meant for.
    pub fn or(&mut self, other: Self) {
        let both: HashSet<Unread> = self.unread.iter().cloned().collect();
        let (own, more): (Vec<Unread>, Vec<Unread>) =
            other.unread.into_iter().partition(Unread::is_from_here);
        let own: HashSet<Unread> = own.into_iter().collect();
        self.unread
            .retain(|each| !each.is_from_here() || own.contains(each));
        let more = more.into_iter().filter(|each| !both.contains(each));
        self.unread.extend(more);
        self.server_scripts.extend(other.server_scripts.into_all());
        self.leads.extend(other.leads.into_all());
        self.links.extend(other.links.into_all());
        self.deep |= other.deep;
    }

    /// All of it, as `disk` was asked for it; what cannot be read at its
    /// line in `text`, where it is found there.
    pub fn told(self, text: Option<&str>, disk: &Disk) -> Followed {
        let unread = self.unread.iter().take(HITS);
        let unread = unread.map(|Unread { word, command }| {
            let line = text.map_or(0, |text| line_of(text, word));
            let words = self.commands[*command].split_whitespace();
            let one_line = words.collect::<Vec<_>>().join(" ");
            let excerpt = format!("{word} (in: {one_line})");
            Hit { line, excerpt }
        });
        Followed {
            unread: unread.collect(),
            codex_servers: None,
            server_scripts: self.server_scripts.into_all(),
            leads: self.leads.into_all(),
            links: self.links.into_all(),
            more: self.deep || disk.more(),
        }
    }
}

/// The first line of `text` that holds `word`, or its last part; 0 where
/// none does.
fn line_of(text: &str, word: &str) -> usize {
    let last = word.rsplit('/').next().unwrap_or(word);
    let at = |part: &str| text.lines().position(|line| line.contains(part));
    let found = at(word).or_else(|| (!last.is_empty()).then(|| at(last)).flatten());
    found.map_or(0, |at| at + 1)
}

/// A path as written beside a file in `dir`: from there, or from the home
/// folder with `~/`.
fn resolved(named: &str, dir: &Path, bases: &Bases) -> PathBuf {
    match named.strip_prefix("~/") {
        Some(rest) => bases.home.join(rest),
        None => dir.join(named),
    }
}

/// Whether the real path `path` is in the project or the profile.
fn inside(path: &Path, at: &At) -> bool {
    let mut roots = at.bases.project.iter().chain(&at.bases.dirs);
    roots.any(|root| {
        let base = at.disk.real(root);
        base.is_some_and(|base| path.starts_with(base))
    })
}
