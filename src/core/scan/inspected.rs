//! One file inspected: read once, the rules run on it, and what it leads
//! to followed as far as its own text goes.

mod plugin;
mod several;

use std::path::{Path, PathBuf};

use super::checks::Hit;
use super::follow::{self, Followed, Lead, Reads};
use super::hashes::Hashes;
use super::imports::Mentions;
use super::known::Known;
use super::manifest::Parts;
use super::named::Bases;
use super::names::Link;
use super::read::{self, Content, Raw};
use super::rules::{BROKEN_SERVERS, RUNS_UNREAD, STOPPED};
use super::servers::{self, Servers};
use super::walk::Taken;
use super::{Finding, HITS, Rule, found_in, in_order, outweighed, settings_keys, shown, whole};

pub use several::folders;

/// The most threads the files are read on.
const THREADS: usize = 8;
/// Why a state a plugin names is told of where it seems empty.
const NO_SERVERS: &str = "is named as a plugin's MCP servers, and holds none envai could find";

/// Why a file of many names is told of.
const MANY_NAMES: &str = "is found by more names, or in more folders, than envai reads it by";

/// Why a file that leads to more than is looked for is.
const MANY_NAMED: &str = "names more files, or holds commands deeper inside one another, than envai looks for, and may lead to one not read";

/// What one file holds: what the rules found, whether it is text a judge
/// may read, and the files it leads to.
pub struct Inspected {
    pub server_scripts: Vec<PathBuf>,
    pub findings: Vec<Finding>,
    pub text: Option<PathBuf>,
    pub leads: Vec<Lead>,
    /// The links it leads to them by.
    pub links: Vec<Link>,
    /// The file, where no rule read it as text.
    pub not_text: Option<(PathBuf, NotText)>,
    /// What it would import, where nothing was found to import it yet.
    pub mentions: Mentions,
    /// The parts a plugin's manifest names.
    pub parts: Parts,
    /// What was read of it.
    pub raw: Raw,
}

/// A file of which not all was read as text.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct NotText {
    /// Where it was taken.
    pub sha256: Option<String>,
    pub what: Unread,
}

/// What such a file is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Unread {
    /// None of it is text envai could read.
    Binary,
    /// An agent's own state, of which only the servers were read.
    State,
    /// The same, and by another name a file an agent may read all of.
    LinkedState,
}

/// What a file is read by: the folders its paths start from, and what the
/// files read before it said of it.
#[derive(Clone, Copy)]
pub struct Reading<'a> {
    pub bases: &'a Bases,
    pub hashes: &'a Hashes,
    pub known: &'a Known,
}

/// What the text of a file leads to, beside what the rules find in it.
#[derive(Default)]
struct Told {
    followed: Followed,
    findings: Vec<Finding>,
    set: Vec<(&'static Rule, Hit)>,
    mentions: Vec<String>,
    parts: Parts,
    /// It is in more folders than its paths are read from.
    many: bool,
}

/// How many files are looked at once: one a core, up to `THREADS`.
pub fn threads() -> usize {
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    cores.clamp(1, THREADS)
}

impl Reading<'_> {
    /// Each file inspected, on as many threads as the computer has cores,
    /// up to `THREADS`; in the order given.
    pub fn all(
        &self,
        files: &[&Taken],
        kept: impl Fn(&Path) -> Option<Raw> + Sync,
    ) -> Vec<Inspected> {
        in_order(files, threads(), |taken| {
            let raw = kept(&taken.path).unwrap_or_else(|| Raw::of(taken));
            self.one(taken, raw)
        })
    }

    fn one(&self, taken: &Taken, raw: Raw) -> Inspected {
        let path = &taken.path;
        let content = read::content(taken, &raw, self.hashes);
        // An entry of a marketplace is no file a judge could open.
        let is_entry = matches!(raw, Raw::Entry(_));
        let is_judged = !is_entry && content.is_for_judge(path);
        let text = is_judged.then(|| path.clone());
        let not_all = match &content {
            Content::State(..) if taken.names().any(servers::is_read_as_text) => {
                Some(Unread::LinkedState)
            }
            Content::State(..) => Some(Unread::State),
            _ => content.runs_unread().then_some(Unread::Binary),
        };
        let mut told = match &content {
            Content::Text(bytes) => self.text(taken, bytes),
            Content::State(servers, sha256) => self.state(taken, servers, sha256),
            Content::Opaque(_) if self.starts(taken) => Told::packed(),
            _ => Told::default(),
        };
        if !taken.named.names.is_empty() {
            self.other_kinds(taken, &raw, &content, &mut told);
        }
        let codex_commands = told.followed.codex_servers.take();
        let (mut findings, sha256) = found_in(taken, content, Some(self.bases), codex_commands);
        outweighed(&mut findings, told.set, path, &sha256);
        let mut more = told.findings;
        more.retain(|more| !findings.iter().any(|found| found.rule == more.rule));
        findings.append(&mut more);
        if taken.named.more || told.many {
            findings.push(whole(path.clone(), &STOPPED, MANY_NAMES, sha256.clone()));
        }
        findings.extend(more_named(path, &told.followed, &sha256));
        findings.extend(unread(path, told.followed.unread, &sha256));
        findings.extend(blocked(path, &told.followed.leads, &sha256));
        if is_entry {
            // Its lines are not those of the list it is in.
            findings.iter_mut().for_each(|found| found.line = 0);
        }
        Inspected {
            server_scripts: told.followed.server_scripts,
            findings,
            text,
            leads: told.followed.leads,
            links: told.followed.links,
            not_text: not_all.map(|what| {
                let sha256 = sha256.clone();
                (path.clone(), NotText { sha256, what })
            }),
            mentions: Mentions {
                names: told.mentions,
                sha256,
            },
            parts: told.parts,
            raw,
        }
    }

    /// A file of text, by its name and by what led to it.
    fn text(&self, taken: &Taken, bytes: &[u8]) -> Told {
        let path = &taken.path;
        let text = read::decoded(bytes);
        let named = self.known.parts.of(taken.names());
        let reads = Reads {
            imports: self.known.imports.is_importing(path),
            settings: named.runs,
            on_load: named.commands,
            script: self.known.scripts.of(path),
        };
        let reads = reads.by(taken.names());
        let folders = folders(taken, bytes.len());
        let mut told = Told {
            followed: follow::leads(taken, &text, reads, &folders, self.bases),
            set: settings_keys::found(taken.names(), &text, self.bases),
            many: folders.more,
            ..Told::default()
        };
        if !reads.imports {
            told.mentions = follow::mentions(&text);
        }
        let plugins = self.known.manifests.of(path);
        if !plugins.is_empty() {
            self.manifest(taken, bytes, plugins, &mut told);
        }
        if named.servers {
            self.servers_named(taken, bytes, servers::of_plugin(bytes), &mut told);
        } else if taken.names().any(servers::is_config)
            && let Ok(servers) = servers::read(taken.names(), bytes)
        {
            // What they are told of by is found with the text.
            self.started(taken, &servers, &mut told);
        }
        if named.languages {
            self.servers_named(taken, bytes, servers::of_languages(bytes), &mut told);
        }
        told
    }

    /// An agent's own state, by its `servers`. One a plugin names, with no
    /// server where that name has them, may hold them as only a plugin's
    /// file does: which it starts is not known.
    fn state(&self, taken: &Taken, servers: &Servers, sha256: &str) -> Told {
        let mut told = Told::default();
        self.started(taken, servers, &mut told);
        let none = servers.shown.is_empty() && !taken.names().any(servers::may_be_bare);
        if none && self.known.parts.of(taken.names()).servers {
            let sha256 = Some(sha256.to_owned());
            let seems_empty = whole(taken.path.clone(), &BROKEN_SERVERS, NO_SERVERS, sha256);
            told.findings.push(seems_empty);
        }
        told
    }

    /// What `servers`, which the file holds, lead to as they start.
    fn started(&self, taken: &Taken, servers: &Servers, told: &mut Told) {
        let folders = folders(taken, servers.lines.len());
        told.many |= folders.more;
        let followed = follow::servers(&folders, &servers.commands, self.bases);
        told.followed.also(followed);
    }
}

/// That the file at `path` may lead to more files than were looked for.
pub fn more_named(path: &Path, followed: &Followed, sha256: &Option<String>) -> Option<Finding> {
    let told = || whole(path.to_path_buf(), &STOPPED, MANY_NAMED, sha256.clone());
    followed.more.then(told)
}

/// What a file runs that cannot be read, each at its line.
fn unread(path: &Path, unread: Vec<Hit>, sha256: &Option<String>) -> Vec<Finding> {
    let unread = unread.into_iter().take(HITS);
    let unread = unread.map(|Hit { line, excerpt }| Finding {
        file: path.to_path_buf(),
        line,
        rule: &RUNS_UNREAD,
        excerpt: shown(&excerpt),
        sha256: sha256.clone(),
    });
    unread.collect()
}

/// The files the agent must not be led to that the file at `path` leads
/// to: told of there, and never read.
pub fn blocked(path: &Path, leads: &[Lead], sha256: &Option<String>) -> Vec<Finding> {
    let blocked = leads.iter().filter_map(|lead| Some((lead.blocked?, lead)));
    let blocked = blocked.take(HITS).map(|(rule, lead)| {
        let led_to = lead.path.to_string_lossy();
        whole(path.to_path_buf(), rule, &led_to, sha256.clone())
    });
    blocked.collect()
}
