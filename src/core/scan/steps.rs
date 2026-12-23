//! The scan step by step: the files of the places, then those they lead
//! to, then those these lead to, up to `HOPS` steps. What is learned of a
//! file after it was read (that something runs it, or imports it) is told
//! of all the same, and no file is read again for it.

mod left;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Instant;

use super::follow::{self, Lead};
use super::hashes::Hashes;
use super::imports::Imports;
use super::inspected::{self, Inspected, Reading};
use super::manifest::{Manifests, Parts};
use super::named::Bases;
use super::places::Place;
use super::rules::{NOT_A_FILE, RUNS_UNREAD, SKIPPED, STOPPED, UNOPENED};
use super::walk::{self, Limits, Taken, Walked};
use super::{Finding, Report, command_findings, read, servers, sha256_of_file, whole};

/// How many steps from the places are followed: an import of an import of
/// an import… (Claude follows four).
const HOPS: usize = 5;
/// Why a file that runs is told of.
const NOT_TEXT: &str = "is run, and is not text envai could read";

pub fn scan_within(places: &[Place], bases: &Bases, limits: Limits, hashes: &Hashes) -> Report {
    let mut steps = Steps::default();
    let mut places = places.to_vec();
    for _ in 0..=HOPS {
        let mut leads = steps.imported_late(bases);
        let files = steps.walk(&places, limits);
        leads.extend(steps.inspect(&files, bases, hashes));
        places = steps.next_places(leads);
        if places.is_empty() && !steps.imports.any_late() && steps.parts.unwalked.is_empty() {
            break;
        }
    }
    steps.left(places, bases);
    steps.report()
}

/// What the steps taken so far found, and what they know of the files.
#[derive(Default)]
struct Steps {
    report: Report,
    /// The files read, or told of as none: each only once.
    taken: HashSet<PathBuf>,
    ran: Ran,
    led: Led,
    imports: Imports,
    manifests: Manifests,
    parts: Parts,
}

impl Steps {
    /// What the files found to be imported after they were read import:
    /// followed as their own, but no reference of settings.
    fn imported_late(&mut self, bases: &Bases) -> Vec<Lead> {
        let mut leads = Vec::new();
        for late in self.imports.late(bases) {
            let blocked = inspected::blocked(&late.path, &late.leads, &late.sha256);
            self.report.findings.extend(blocked);
            leads.extend(late.leads);
        }
        self.led.kept(leads)
    }

    /// The files of `places`, and of the parts of plugins no walk came to,
    /// not taken yet; what else the walk came to is told of.
    fn walk(&mut self, places: &[Place], limits: Limits) -> Vec<Taken> {
        let started = Instant::now();
        let walked = walk::walk(places, &mut self.parts.unwalked, limits);
        self.report.took.finding += started.elapsed();
        let Walked {
            files,
            unreadable,
            not_files,
            stopped,
            skipped,
            plugins,
        } = walked;
        plugins.iter().for_each(|at| self.manifests.note(at));
        let findings = &mut self.report.findings;
        let unreadable = unreadable.into_iter();
        findings
            .extend(unreadable.map(|(file, why)| {
                whole(file, &UNOPENED, &format!("cannot be read: {why}"), None)
            }));
        for file in not_files {
            if self.taken.insert(file.clone()) {
                self.ran.not_text.insert(file.clone(), None);
                findings.push(whole(file, &NOT_A_FILE, NOT_A_FILE.why, None));
            }
        }
        let why = format!("stopped after {} files and folders", limits.files);
        let stopped = stopped.into_iter();
        findings.extend(stopped.map(|place| whole(place, &STOPPED, &why, None)));
        let skipped = skipped.into_iter();
        findings.extend(skipped.map(|folder| whole(folder, &SKIPPED, SKIPPED.why, None)));
        let files = files.into_iter();
        files
            .filter(|file| self.taken.insert(file.path.clone()))
            .collect()
    }

    /// The files inspected, the plugins' manifests first: how a file is
    /// read may be told in one. What they lead to, in the order found.
    fn inspect(&mut self, files: &[Taken], bases: &Bases, hashes: &Hashes) -> Vec<Lead> {
        let started = Instant::now();
        let is_manifest = |file: &&Taken| !self.manifests.of(&file.path).is_empty();
        let (first, rest): (Vec<&Taken>, Vec<&Taken>) = files.iter().partition(is_manifest);
        let mut found = HashMap::with_capacity(files.len());
        for files in [first, rest] {
            let reading = Reading {
                bases,
                hashes,
                imports: &self.imports,
                manifests: &self.manifests,
                parts: &self.parts,
            };
            let each = reading.all(&files).into_iter();
            for (file, mut each) in files.into_iter().zip(each) {
                self.parts.add(std::mem::take(&mut each.parts));
                found.insert(&file.path, each);
            }
        }
        self.report.took.checking += started.elapsed();
        let mut leads = Vec::new();
        for file in files {
            if let Some(each) = found.remove(&file.path) {
                leads.extend(self.take(&file.path, each));
            }
        }
        leads
    }

    /// What was found in the file at `path` told of; the files it leads to
    /// that may be read.
    fn take(&mut self, path: &Path, found: Inspected) -> Vec<Lead> {
        if follow::settings(path) || servers::is_config(path) {
            let leads = found.leads.iter();
            let references = leads.map(|lead| (lead.path.clone(), path.to_path_buf()));
            self.report.references.extend(references);
        }
        self.led.server_scripts.extend(found.server_scripts);
        self.report.findings.extend(found.findings);
        self.report.read.extend(found.text);
        if let Some((file, sha256)) = found.not_text {
            self.ran.not_text.insert(file, sha256);
        }
        self.imports.keep(path.to_path_buf(), found.mentions);
        self.led.kept(found.leads)
    }

    /// The files led to that were not read yet, once each; those imported
    /// are marked to read their own imports.
    fn next_places(&mut self, leads: Vec<Lead>) -> Vec<Place> {
        let mut met = HashSet::new();
        let mut places = Vec::new();
        for lead in leads {
            if lead.runs {
                self.ran.running.insert(lead.path.clone());
            }
            if lead.imports {
                self.imports.mark(&lead.path);
            }
            if !self.taken.contains(&lead.path) && met.insert(lead.path.clone()) {
                places.push(Place::File(lead.path));
            }
        }
        places
    }

    /// All that was found, with what is known only once every step is taken.
    fn report(self) -> Report {
        let Self {
            mut report,
            ran,
            led,
            ..
        } = self;
        report.findings.extend(ran.unread());
        report.read.retain(|path| !led.blocked.contains(path));
        let started = report.read.iter();
        for path in started.filter(|path| led.server_scripts.contains(*path)) {
            if let Ok(bytes) = read::limited(path, read::LARGEST) {
                let text = read::decoded(&bytes);
                let found = command_findings(path, text.lines(), &read::sha256(&bytes));
                report.findings.extend(found);
            }
        }
        // A hook can run a file of any name, even one already found as prose.
        if !led.scripts.is_empty() {
            report.read.sort_by_key(|path| !led.scripts.contains(path));
        }
        report
    }
}

/// The files led to, by what is done with them.
#[derive(Default)]
struct Led {
    /// Never to be read, nor given to a judge.
    blocked: HashSet<PathBuf>,
    /// What an MCP server starts.
    server_scripts: HashSet<PathBuf>,
    /// What is led to in any way but an import.
    scripts: HashSet<PathBuf>,
}

impl Led {
    /// The leads that may be followed, each noted as what it is.
    fn kept(&mut self, leads: Vec<Lead>) -> Vec<Lead> {
        let mut kept = Vec::with_capacity(leads.len());
        for lead in leads {
            if lead.blocked.is_some() {
                self.blocked.insert(lead.path);
                continue;
            }
            if !lead.imports {
                self.scripts.insert(lead.path.clone());
            }
            kept.push(lead);
        }
        kept
    }
}

/// What runs, and what is not text, across the whole scan: a file may be
/// found in a folder before something is found to run it.
#[derive(Default)]
struct Ran {
    /// The files something runs.
    running: HashSet<PathBuf>,
    /// The files no rule read as text, with their SHA-256 where known.
    not_text: HashMap<PathBuf, Option<String>>,
}

impl Ran {
    /// What runs and is not text, each once, in the order of its path.
    fn unread(self) -> Vec<Finding> {
        let mut unread: Vec<(PathBuf, Option<String>)> = self
            .not_text
            .into_iter()
            .filter(|(file, _)| self.running.contains(file))
            .collect();
        unread.sort();
        let found = unread.into_iter().map(|(file, sha256)| {
            // What only shows was not hashed as it was read; a pipe is
            // never opened.
            let hashed = || file.is_file().then(|| sha256_of_file(&file).ok()).flatten();
            let sha256 = sha256.or_else(hashed);
            whole(file, &RUNS_UNREAD, NOT_TEXT, sha256)
        });
        found.collect()
    }
}

#[cfg(test)]
mod tests;
