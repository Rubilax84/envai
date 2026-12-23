//! One file inspected: read once, the rules run on it, and what it leads
//! to followed as far as its own text goes.

mod plugin;

use std::path::{Path, PathBuf};

use super::checks::Hit;
use super::follow::{self, Followed, Lead, Reads};
use super::hashes::Hashes;
use super::imports::{Imports, Mentions};
use super::manifest::{Manifests, Parts};
use super::named::Bases;
use super::read::{self, Content};
use super::rules::{BROKEN_SERVERS, RUNS_UNREAD};
use super::servers::{self, Servers};
use super::walk::Taken;
use super::{
    Finding, HITS, Rule, contents, found_in, in_order, outweighed, settings_keys, shown, whole,
};

/// The most threads the files are read on.
const THREADS: usize = 8;
/// Why a file of servers a plugin names is told of where it seems empty.
const NO_SERVERS: &str = "is named as a plugin's MCP servers, and holds none envai could find";

/// What one file holds: what the rules found, whether it is text a judge
/// may read, and the files it leads to.
pub struct Inspected {
    pub server_scripts: Vec<PathBuf>,
    pub findings: Vec<Finding>,
    pub text: Option<PathBuf>,
    pub leads: Vec<Lead>,
    /// The file, where no rule read it as text, with its SHA-256 where it
    /// was taken.
    pub not_text: Option<(PathBuf, Option<String>)>,
    /// What it would import, where nothing was found to import it yet.
    pub mentions: Mentions,
    /// The parts a plugin's manifest names.
    pub parts: Parts,
}

/// What a file is read by: the folders its paths start from, and what the
/// files read before it said of it.
#[derive(Clone, Copy)]
pub struct Reading<'a> {
    pub bases: &'a Bases,
    pub hashes: &'a Hashes,
    pub imports: &'a Imports,
    pub manifests: &'a Manifests,
    pub parts: &'a Parts,
}

/// What the text of a file leads to, beside what the rules find in it.
#[derive(Default)]
struct Told {
    followed: Followed,
    findings: Vec<Finding>,
    set: Vec<(&'static Rule, Hit)>,
    mentions: Vec<String>,
    parts: Parts,
}

impl Reading<'_> {
    /// Each file inspected, on as many threads as the computer has cores,
    /// up to `THREADS`; in the order given.
    pub fn all(&self, files: &[&Taken]) -> Vec<Inspected> {
        let cores = std::thread::available_parallelism().map_or(1, usize::from);
        in_order(files, cores.clamp(1, THREADS), |taken| self.one(taken))
    }

    fn one(&self, taken: &Taken) -> Inspected {
        let path = &taken.path;
        let content = contents(taken, self.hashes);
        let text = content.is_text().then(|| path.clone());
        let not_text = content.runs_unread();
        let mut told = match &content {
            Content::Text(bytes) => self.text(taken, bytes),
            Content::Servers(servers) => self.servers(path, servers),
            Content::Opaque(_) if self.starts(path) => Told::packed(),
            _ => Told::default(),
        };
        let codex_commands = told.followed.codex_servers.take();
        let (mut findings, sha256) = found_in(taken, content, Some(self.bases), codex_commands);
        outweighed(&mut findings, told.set, path, &sha256);
        let mut more = told.findings;
        more.retain(|more| !findings.iter().any(|found| found.rule == more.rule));
        findings.append(&mut more);
        findings.extend(unread(path, told.followed.unread, &sha256));
        findings.extend(blocked(path, &told.followed.leads, &sha256));
        Inspected {
            server_scripts: told.followed.server_scripts,
            findings,
            text,
            leads: told.followed.leads,
            not_text: not_text.then(|| (path.clone(), sha256.clone())),
            mentions: Mentions {
                names: told.mentions,
                sha256,
            },
            parts: told.parts,
        }
    }

    /// A file of text, by its name and by what led to it.
    fn text(&self, taken: &Taken, bytes: &[u8]) -> Told {
        let path = &taken.path;
        let text = read::decoded(bytes);
        let named = self.parts.of(path);
        let reads = Reads {
            imports: follow::imports(path) || self.imports.is_importing(path),
            settings: named.runs,
            on_load: named.commands,
        };
        let mut told = Told {
            followed: follow::leads(path, &text, reads, self.bases),
            set: settings_keys::found(path, &text, self.bases),
            ..Told::default()
        };
        if !reads.imports {
            told.mentions = follow::mentions(&text);
        }
        let plugins = self.manifests.of(path);
        if !plugins.is_empty() {
            self.manifest(taken, bytes, plugins, &mut told);
        }
        if named.servers {
            self.servers_named(taken, bytes, servers::of_plugin(bytes), &mut told);
        }
        if named.languages {
            self.servers_named(taken, bytes, servers::of_languages(bytes), &mut told);
        }
        told
    }

    /// A file of MCP servers by its name. One a plugin names, with no
    /// server where that name has them, may hold them as only a plugin's
    /// file does: which it starts is not known.
    fn servers(&self, path: &Path, servers: &Servers) -> Told {
        let mut told = Told {
            followed: follow::servers(path, &servers.commands, self.bases),
            ..Told::default()
        };
        let none = servers.shown.is_empty() && !servers::may_be_bare(path);
        if none && self.parts.of(path).servers {
            let sha256 = Some(servers.sha256.clone());
            told.findings.push(whole(
                path.to_path_buf(),
                &BROKEN_SERVERS,
                NO_SERVERS,
                sha256,
            ));
        }
        told
    }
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
