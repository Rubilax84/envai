//! The scan step by step: the files of the places, then those they lead
//! to, then those these lead to, up to `HOPS` steps. What is learned of a
//! file after it was read (that something runs it, or imports it) is told
//! of all the same, and no file is read again for it.

mod entries;
mod kept;
mod left;
mod ran;
mod readmes;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Instant;

use super::follow::{self, Followed, Lead};
use super::hashes::Hashes;
use super::inspected::{self, Inspected, NotText, Reading, Unread};
use super::known::{Known, Reads};
use super::named::Bases;
use super::names::Folders;
use super::places::Place;
use super::rules::{NOT_A_FILE, SKIPPED, STOPPED, UNOPENED};
use super::ties::Said;
use super::walk::{self, Limits, Taken, Walked};
use super::{Finding, Report, command_findings, manifest, read, servers, whole};
use crate::core::plain_file;
use entries::{Entries, Given};
use kept::{Changed, Kept};
use ran::Ran;
use readmes::Looked;

/// How many steps from the places are followed: an import of an import of
/// an import… (Claude follows four).
const HOPS: usize = 5;
/// Why a file is told of that was read, and not by all that is known of it.
const NOT_KEPT: &str = "is found by another name, named by a plugin or given to a shell, after there was no room to keep it";

pub fn scan_said(
    places: &[Place],
    said: &Said,
    bases: &Bases,
    limits: Limits,
    hashes: &Hashes,
) -> Report {
    let mut steps = Steps {
        known: Known::from(said),
        ran: Ran {
            running: said.running.iter().cloned().collect(),
            ..Ran::default()
        },
        ..Steps::default()
    };
    let mut places = places.to_vec();
    for _ in 0..=HOPS {
        let mut leads = steps.imported_late(bases);
        let files = steps.walk(&places, limits);
        leads.extend(steps.inspect(files, bases, hashes));
        leads.extend(steps.read_again(bases, hashes));
        places = steps.next_places(leads);
        if places.is_empty() && !steps.is_behind() && steps.known.parts.unwalked.is_empty() {
            break;
        }
    }
    steps.left(places, bases, hashes);
    steps.untold(hashes);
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
    known: Known,
    kept: Kept,
    entries: Entries,
}

impl Steps {
    /// What the files found to be imported after they were read import:
    /// followed as their own, but no reference of settings.
    fn imported_late(&mut self, bases: &Bases) -> Vec<Lead> {
        let mut leads = Vec::new();
        let folders = |path: &Path| match self.kept.taken(path) {
            Some(taken) => inspected::folders(taken, 0),
            None => Folders::alone(path),
        };
        for late in self.known.imports.late(bases, folders) {
            let more = inspected::more_named(&late.path, &late.followed, &late.sha256);
            self.report.findings.extend(more);
            let Followed {
                leads: led, links, ..
            } = late.followed;
            let blocked = inspected::blocked(&late.path, &led, &late.sha256);
            self.report.findings.extend(blocked);
            for (link, real) in links {
                self.known.names.note(link, &real);
            }
            let led = self.led.kept(led);
            led.iter()
                .for_each(|lead| self.report.ties.tie(&late.path, lead));
            leads.extend(led);
        }
        leads
    }

    /// The files of `places`, and of the parts of plugins no walk came to,
    /// not taken yet; what else the walk came to is told of.
    fn walk(&mut self, places: &[Place], limits: Limits) -> Vec<Taken> {
        let started = Instant::now();
        let walked = walk::walk(places, &mut self.known.parts.unwalked, limits);
        self.report.took.finding += started.elapsed();
        let Walked {
            files,
            unreadable,
            not_files,
            stopped,
            skipped,
            plugins,
            names,
        } = walked;
        plugins.iter().for_each(|at| self.known.manifests.note(at));
        self.known.names.add(names);
        let findings = &mut self.report.findings;
        let unreadable = unreadable.into_iter();
        findings
            .extend(unreadable.map(|(file, why)| {
                whole(file, &UNOPENED, &format!("cannot be read: {why}"), None)
            }));
        for file in not_files {
            if self.taken.insert(file.clone()) {
                let not_text = NotText {
                    sha256: None,
                    what: Unread::Binary,
                };
                self.ran.not_text.insert(file.clone(), not_text);
                findings.push(whole(file, &NOT_A_FILE, NOT_A_FILE.why, None));
            }
        }
        let why = format!("stopped after {} files and folders", limits.files);
        let stopped = stopped.into_iter();
        findings.extend(stopped.map(|place| whole(place, &STOPPED, &why, None)));
        let skipped = skipped.into_iter();
        findings.extend(skipped.map(|folder| whole(folder, &SKIPPED, SKIPPED.why, None)));
        let mut new = Vec::with_capacity(files.len());
        for mut file in files {
            if !self.taken.insert(file.path.clone()) {
                self.kept.found_again(&file);
                continue;
            }
            file.named = self.known.names.of(&file.path, 0);
            new.push(file);
        }
        new.extend(self.entries_of(&new));
        new
    }

    /// What marketplaces say of the plugins `files` are in, of those not met
    /// before: read as files of their own, and as manifests of the plugins.
    fn entries_of(&mut self, files: &[Taken]) -> Vec<Taken> {
        let mut new = Vec::new();
        for given in self.entries.of(files) {
            let Given {
                entry,
                root,
                is_own,
            } = given;
            let named = manifest::named(&root, &entry.value);
            let sha256 = entry.given_sha256().unwrap_or_default();
            let entries = &mut self.report.ties.entries;
            entries.note(&entry.file, &sha256, named, is_own.then(|| root.clone()));
            self.known.manifests.note_entry(&entry.file, root);
            if self.taken.insert(entry.file.clone()) {
                new.push(Taken::alone(entry.file, false));
            }
        }
        new
    }

    /// The lists of marketplaces that keep an entry of a plugin met from being
    /// told, told of themselves; one that was read, as in a folder of skills,
    /// may have been told of for that already.
    fn untold(&mut self, hashes: &Hashes) {
        let report = &mut self.report;
        for untold in self.entries.untold() {
            let told = untold.told(hashes);
            report.ties.entries.note_untold(&told);
            let is_same = |it: &Finding| it.file == told.file && it.rule == told.rule;
            if !report.findings.iter().any(is_same) {
                report.findings.push(told);
            }
        }
    }

    /// Whether what was learned last says more of files already read.
    fn is_behind(&self) -> bool {
        self.known.imports.any_late() || self.kept.is_behind(&self.known)
    }

    /// The files read before all that is known of them now, looked through
    /// again as it says, from what was kept of them. What they lead to.
    fn read_again(&mut self, bases: &Bases, hashes: &Hashes) -> Vec<Lead> {
        let Changed { files, lost } = self.kept.changed(&mut self.known);
        let lost = lost
            .into_iter()
            .map(|file| whole(file, &STOPPED, NOT_KEPT, None));
        self.report.findings.extend(lost);
        if files.is_empty() {
            return Vec::new();
        }
        let again: HashSet<&Path> = files.iter().map(|file| file.path.as_path()).collect();
        let is_again = |path: &PathBuf| again.contains(path.as_path());
        self.report.findings.retain(|found| !is_again(&found.file));
        self.report.read.retain(|path| !is_again(path));
        self.ran.not_text.retain(|path, _| !is_again(path));
        self.inspect(files, bases, hashes)
    }

    /// The files inspected, the plugins' manifests first: how a file is
    /// read may be told in one. What they lead to, in the order found.
    fn inspect(&mut self, files: Vec<Taken>, bases: &Bases, hashes: &Hashes) -> Vec<Lead> {
        let started = Instant::now();
        let is_manifest = |file: &&Taken| !self.known.manifests.of(&file.path).is_empty();
        let (first, rest): (Vec<&Taken>, Vec<&Taken>) = files.iter().partition(is_manifest);
        let mut found = HashMap::with_capacity(files.len());
        for files in [first, rest] {
            let reading = Reading {
                bases,
                hashes,
                known: &self.known,
            };
            let each = reading.all(&files, |path| {
                let kept = self.kept.raw(path);
                kept.or_else(|| self.entries.raw(path))
            });
            let reads: Vec<Reads> = files.iter().map(|file| self.known.of(file)).collect();
            for ((file, reads), mut each) in files.into_iter().zip(reads).zip(each) {
                self.known.parts.add(std::mem::take(&mut each.parts));
                found.insert(&file.path, (each, reads));
            }
        }
        self.report.took.checking += started.elapsed();
        let mut leads = Vec::new();
        for file in &files {
            if let Some((each, reads)) = found.remove(&file.path) {
                leads.extend(self.take(file, each, reads));
            }
        }
        leads
    }

    /// What was found in `file`, read as `reads` says, told of; the
    /// files it leads to that may be read.
    fn take(&mut self, file: &Taken, found: Inspected, reads: Reads) -> Vec<Lead> {
        let path = &file.path;
        let starts = |name: &Path| follow::settings(name) || servers::is_config(name);
        if file.names().any(starts) {
            let leads = found.leads.iter();
            let references = leads.map(|lead| (lead.path.clone(), path.clone()));
            self.report.references.extend(references);
        }
        self.led.server_scripts.extend(found.server_scripts);
        self.report.findings.extend(found.findings);
        self.report.read.extend(found.text);
        self.ran.not_text.extend(found.not_text);
        for (link, real) in found.links {
            self.known.names.note(link, &real);
        }
        self.known.imports.keep(path.clone(), found.mentions);
        self.kept.keep(file.clone(), reads, found.raw);
        let leads = self.led.kept(found.leads);
        leads
            .iter()
            .for_each(|lead| self.report.ties.tie(path, lead));
        leads
    }

    /// The files led to that were not read yet, once each; those imported
    /// are marked to read their own imports, those given to a shell to be
    /// followed as its scripts.
    fn next_places(&mut self, leads: Vec<Lead>) -> Vec<Place> {
        let mut met = HashSet::new();
        let mut places = Vec::new();
        for lead in leads {
            if lead.runs {
                self.ran.running.insert(lead.path.clone());
            }
            if lead.imports {
                self.known.imports.mark(&lead.path);
            }
            if let Some(script) = lead.script {
                self.known.scripts.note(&lead.path, script);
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
            known,
            kept,
            ..
        } = self;
        report.findings.extend(ran.unread(&known.imports));
        report.read.retain(|path| !led.blocked.contains(path));
        let started = report.read.iter();
        for path in started.filter(|path| led.server_scripts.contains(*path)) {
            if let Ok(bytes) = plain_file::bytes_up_to(path, read::LARGEST) {
                let text = read::decoded(&bytes);
                let found = command_findings(path, text.lines(), &read::trusted_as(path, &bytes));
                report.findings.extend(found);
            }
        }
        // A hook can run a file of any name, even one already found as prose.
        if !led.scripts.is_empty() {
            report.read.sort_by_key(|path| !led.scripts.contains(path));
        }
        report.ties.readmes = Looked {
            findings: &report.findings,
            kept: &kept,
            manifests: &known.manifests,
            ties: &report.ties,
            led: &led,
        }
        .readmes();
        report.ties.names = known.names;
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
    /// The files another names, but to import one it may.
    fn named(&self) -> impl Iterator<Item = &Path> {
        let named = self.scripts.iter().chain(&self.blocked);
        named.map(PathBuf::as_path)
    }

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

#[cfg(test)]
mod tests;
