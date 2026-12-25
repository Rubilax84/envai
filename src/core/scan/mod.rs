//! Reads what an agent will load as instructions (its rules, skills,
//! agents, commands, settings with hooks, and the scripts skills carry)
//! for what makes an agent run a stranger's program, send a secret away or
//! keep something from the person. Nothing read is ever run.

mod agent_call;
pub mod allowed;
mod approvals;
mod archives;
mod attached;
pub mod autorun;
mod canary;
mod carried;
mod ceiling;
mod checks;
pub mod choose;
pub mod cli;
pub(crate) mod codex_config;
mod commands;
mod disk;
mod emoji;
mod eval_noun;
pub mod exposure;
mod fetched;
mod fold;
mod follow;
mod forbidden;
mod frontmatter;
mod guards;
mod hashes;
mod imports;
mod inspected;
mod itself;
pub mod judge;
mod known;
pub(crate) mod language;
pub mod last_said;
mod local;
mod manifest;
mod markers;
pub mod marketplace;
mod members;
mod memo;
mod mentions;
mod mixed;
mod named;
mod names;
mod nested;
mod obeyed;
mod once;
pub mod only;
pub mod opinion;
mod pinned;
pub(crate) mod piped;
mod places;
mod prose;
pub mod ran;
mod read;
pub mod readme;
mod rules;
mod runs;
mod scratch;
mod script;
mod secret_words;
mod secrets;
mod seen;
mod sent;
mod servers;
pub mod settings;
mod settings_keys;
mod shell;
mod shells;
mod shown;
mod similar;
mod source;
mod source_map;
mod stand_ins;
mod steps;
pub mod store;
mod ties;
pub mod told;
mod tongues;
mod trust;
mod walk;
mod warned;
mod written;
mod zip;

use std::borrow::Cow;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

pub use hashes::Hashes;
pub use manifest::above as manifests_above;
pub use named::Bases;
pub use places::{
    BELOW, Managed, Named, Place, below, beyond, folders, given, in_folders, managed,
    managed_files, under,
};
pub use read::{sha256, sha256_of_file};
pub use rules::{
    BROKEN_SERVERS, LOADER_ENV, NOT_A_FILE, NOT_ALL_LISTED, OPAQUE, README_COMMAND, RUNS_UNREAD,
    Rule, SKIPPED, STOPPED, Severity, TEXT, UNOPENED, UNREADABLE,
};
pub use shell::{Redirect, Word};
pub use shown::{escaped, shown};
pub use ties::{Outside, Said, Ties, Uses};
pub use trust::{
    AsTrusted, Held, Listed, Trusted, Update, hash_now, is_of_what_it_leads_to, on_disk, path_key,
    path_of, plugin_of,
};

use super::git::Short;
use checks::{Hit, Text};
use read::{Content, Raw};
use walk::{LIMITS, Taken};

/// How many times one rule is told of in one file: the file is trusted or
/// not as a whole.
const HITS: usize = 5;

/// Something a rule found.
#[derive(Debug)]
pub struct Finding {
    /// Its real path.
    pub file: PathBuf,
    /// From 1; 0 is the file as a whole.
    pub line: usize,
    pub rule: &'static Rule,
    /// Safe to print.
    pub excerpt: String,
    /// Of the file's bytes as they were read; none where they could not be.
    pub sha256: Option<String>,
}

#[derive(Debug, Default)]
pub struct Report {
    pub findings: Vec<Finding>,
    /// The files whose text the rules read, which a judge may read too.
    pub read: Vec<PathBuf>,
    /// Real paths named by settings or MCP commands, with a referring file.
    pub references: std::collections::BTreeMap<PathBuf, PathBuf>,
    /// What the files read say of each other's reading.
    pub ties: Ties,
    /// By the folder of a plugin's version, what it did to what a person had
    /// trusted of another one.
    pub updates: std::collections::BTreeMap<PathBuf, Update>,
    pub took: Stages,
}

/// How long each stage of a scan took, over every step it followed.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Stages {
    /// Listing the files of the places and of what they lead to.
    pub finding: Duration,
    /// Reading the files and running the rules on them, at once.
    pub checking: Duration,
}

impl Report {
    /// Without what a person trusts, in a plugin's update too where that
    /// left it all as it was.
    pub fn untrusted(self, trusted: &Trusted) -> Self {
        let findings = self.findings;
        let mut report = Self {
            findings: Vec::new(),
            ..self
        };
        report.add_untrusted(findings, trusted);
        report
    }

    /// Adds those of `found`, a judge's as the rules', that a person does not
    /// trust.
    pub fn add_untrusted(&mut self, mut found: Vec<Finding>, trusted: &Trusted) {
        found.retain(|it| !trusted.trusts(&it.file, it.sha256.as_deref()));
        self.findings.extend(found);
        for (root, update) in trusted.updates(&self.findings, &self.ties) {
            self.updates.entry(root).or_default().append(update);
        }
        let quiet = self.updates.values().filter(|update| update.is_quiet());
        let quiet: HashSet<&PathBuf> = quiet.flat_map(|update| &update.same).collect();
        self.findings
            .retain(|it| !quiet.contains(&it.file) || trust::is_of_what_it_leads_to(it.rule));
    }

    pub fn dangers(&self) -> impl Iterator<Item = &Finding> {
        self.of(Severity::Danger)
    }

    /// What the agent may read as instructions and was not read through.
    pub fn unread(&self) -> impl Iterator<Item = &Finding> {
        self.cautions().filter(|f| rules::is_unread(f.rule))
    }

    pub fn cautions(&self) -> impl Iterator<Item = &Finding> {
        self.of(Severity::Caution)
    }

    /// How many files could not be read through: not opened, or not text
    /// the rules could read (an archive, compiled code, a file over 1 MB).
    pub fn unreadable(&self) -> usize {
        let unread = [&UNOPENED, &UNREADABLE, &OPAQUE];
        let found = self.findings.iter();
        let files = found.filter(|found| unread.iter().any(|rule| rule.id == found.rule.id));
        let files: HashSet<&Path> = files.map(|found| found.file.as_path()).collect();
        files.len()
    }

    fn of(&self, severity: Severity) -> impl Iterator<Item = &Finding> {
        let found = self.findings.iter();
        found.filter(move |found| found.rule.severity == severity)
    }
}

/// What `places` hold, and the files they lead to (the scripts of hooks,
/// imports); paths named relative start from `bases`; the hashes of large
/// files kept in `config_dir`.
pub fn scan(places: &[Place], bases: &Bases, config_dir: &Path) -> Report {
    scan_said(places, &Said::default(), bases, config_dir)
}

/// The same, of files something is `said` of beforehand.
pub fn scan_said(places: &[Place], said: &Said, bases: &Bases, config_dir: &Path) -> Report {
    let hashes = Hashes::load(config_dir);
    let report = steps::scan_said(places, said, bases, LIMITS, &hashes);
    // Only a cache: without it, the next run hashes again.
    let _ = hashes.save(config_dir);
    report
}

/// That the folders below `project` were not all listed, and why.
pub fn not_all_listed(project: &Path, why: &Short) -> Finding {
    let why = match why {
        Short::Outside(_) => why.to_string(),
        _ => format!("{why}; the rest were not read"),
    };
    whole(project.to_path_buf(), &NOT_ALL_LISTED, &why, None)
}

/// `work` done on each of `items` on up to `threads` threads, no more than
/// there are items, each taking the next item none took yet, so that a few
/// large ones keep no thread waiting on the rest; on this one where one is
/// enough. What came of each, in the order of `items`.
fn in_order<T: Sync, R: Send>(
    items: &[T],
    threads: usize,
    work: impl Fn(&T) -> R + Sync,
) -> Vec<R> {
    let threads = threads.min(items.len());
    if threads <= 1 {
        return items.iter().map(work).collect();
    }
    let next = AtomicUsize::new(0);
    let mut done: Vec<(usize, R)> = std::thread::scope(|scope| {
        let each = (0..threads).map(|_| {
            scope.spawn(|| {
                let mut done = Vec::new();
                loop {
                    let at = next.fetch_add(1, Ordering::Relaxed);
                    let Some(item) = items.get(at) else {
                        return done;
                    };
                    done.push((at, work(item)));
                }
            })
        });
        let running: Vec<_> = each.collect();
        let done = running.into_iter().map(|thread| thread.join());
        done.flat_map(|done| done.unwrap_or_else(|panic| std::panic::resume_unwind(panic)))
            .collect()
    });
    done.sort_unstable_by_key(|(at, _)| *at);
    done.into_iter().map(|(_, found)| found).collect()
}

/// What a person names to trust, read as it is read in a folder of skills;
/// and the SHA-256 of what was read, where it could be.
pub fn scan_one(path: &Path) -> (Vec<Finding>, Option<String>) {
    let taken = Taken::alone(path.to_path_buf(), true);
    let content = read::content(&taken, &Raw::of(&taken), &Hashes::default());
    let shows = matches!(content, Content::Other);
    let (found, sha256) = found_in(&taken, content, None, None);
    // What only shows is trusted by its bytes too, where something runs it.
    let sha256 = match shows {
        true => sha256_of_file(path).ok(),
        false => sha256,
    };
    (found, sha256)
}

/// Each name and hash a start asks for the file at `path` with, where it
/// holds `bytes`: of a file of servers the hash of what it starts, and of an
/// archive also what was found in it, by names of their own.
pub fn asked_as(path: &Path, bytes: &[u8]) -> Vec<(PathBuf, String)> {
    let sha256 = read::sha256(bytes);
    if servers::is_config(path) {
        let hash = servers::read([path], bytes).map_or(sha256, |servers| servers.sha256);
        return vec![(path.to_path_buf(), hash)];
    }
    let packed = archives::named(path).then(|| members::scan(path, bytes, &sha256));
    let packed = packed.flatten().unwrap_or_default().into_iter();
    let packed = packed.filter_map(|it| Some((it.file, it.sha256?)));
    packed
        .chain([(path.to_path_buf(), sha256.clone())])
        .collect()
}

/// What the rules find in what a file holds, and its SHA-256 where its
/// bytes could be read.
fn found_in(
    taken: &Taken,
    content: Content,
    bases: Option<&Bases>,
    codex_commands: Option<Vec<String>>,
) -> (Vec<Finding>, Option<String>) {
    let at = || taken.path.clone();
    let alone = |rule: &'static Rule, why: &str, sha256: String| {
        (
            vec![whole(at(), rule, why, Some(sha256.clone()))],
            Some(sha256),
        )
    };
    match content {
        Content::Text(bytes) => {
            let sha256 = read::sha256(&bytes);
            let mut found = checked(taken, &bytes, &sha256, bases);
            if taken.names().any(codex_config::is_config) {
                let commands = codex_commands.unwrap_or_else(|| mcp(&bytes));
                found.extend(command_findings(
                    &taken.path,
                    commands.iter().map(String::as_str),
                    &sha256,
                ));
            }
            for name in similar::folders(taken.names()).iter().take(HITS) {
                found.push(whole(at(), &rules::LOOK_ALIKE, name, Some(sha256.clone())));
            }
            (found, Some(sha256))
        }
        Content::Servers(servers) => {
            let sha256 = servers.sha256;
            let mut found = checked(taken, servers.lines.as_bytes(), &sha256, None);
            for found in &mut found {
                // Shown without the values of its env and headers.
                if let Some(line) = found
                    .line
                    .checked_sub(1)
                    .and_then(|at| servers.shown.get(at))
                {
                    found.excerpt = shown(line);
                }
                // Its lines are of what it starts, not of the file.
                found.line = 0;
            }
            let loaders = servers.loaders.iter().take(HITS);
            found.extend(loaders.map(|set| whole(at(), &LOADER_ENV, set, Some(sha256.clone()))));
            found.extend(command_findings(
                &taken.path,
                servers.commands.iter().map(String::as_str),
                &sha256,
            ));
            (found, Some(sha256))
        }
        Content::BrokenServers(bytes, why) => {
            let sha256 = read::sha256(&bytes);
            let mut found = vec![whole(at(), &BROKEN_SERVERS, &why, Some(sha256.clone()))];
            found.extend(checked(taken, &bytes, &sha256, bases));
            (found, Some(sha256))
        }
        Content::TooLarge(sha256) => alone(&UNREADABLE, TOO_LARGE, sha256),
        Content::Program(sha256) => alone(&UNREADABLE, PROGRAM, sha256),
        Content::Archive(bytes) => {
            let hash = read::sha256(&bytes);
            match members::scan(&taken.path, &bytes, &hash) {
                Some(found) => (found, Some(hash)),
                None => alone(&UNREADABLE, "cannot check the archive", hash),
            }
        }
        Content::UnreadableArchive => (
            vec![whole(at(), &UNREADABLE, "cannot check the archive", None)],
            None,
        ),
        Content::Opaque(sha256) => alone(&OPAQUE, OPAQUE.why, sha256),
        Content::NotAFile => (vec![whole(at(), &NOT_A_FILE, NOT_A_FILE.why, None)], None),
        Content::Unopened(why) => (vec![whole(at(), &UNOPENED, &why, None)], None),
        Content::Other => (Vec::new(), None),
    }
}

/// Why a file is not read through.
const TOO_LARGE: &str = "is over 1 MB, too large to read through";
const PROGRAM: &str = "is a program, which nobody can read";

/// What the rules find in the text; the hash is taken only for a file
/// something was found in.
fn checked(taken: &Taken, bytes: &[u8], sha256: &str, bases: Option<&Bases>) -> Vec<Finding> {
    let text = read::decoded(bytes);
    let disk = disk::Disk::default();
    let at = bases.map(|bases| named::At {
        lines: named::Lines::Script,
        ..named::At::written(&taken.path, None, bases, &disk)
    });
    let kept = |bases| {
        let mut names = taken.names();
        names.all(|name| approvals::kept_in(name, bases))
    };
    let mut hits: Vec<(&'static Rule, Hit)> = Vec::new();
    for markup in taken.as_pages() {
        let mut each = contextual(&text, markup, at);
        if !each.is_empty() && bases.is_some_and(kept) {
            approvals::weigh(&mut each, &text, |text| contextual(text, markup, at));
        }
        match hits.is_empty() {
            true => hits = each,
            false => add_new(&mut hits, each),
        }
    }
    found_at(taken, hits, sha256)
}

/// Adds those of `more` not found yet: the same text read in another way
/// tells the same of a line once.
fn add_new(hits: &mut Vec<(&'static Rule, Hit)>, more: Vec<(&'static Rule, Hit)>) {
    let key = |(rule, hit): &(&'static Rule, Hit)| (rule.id, rule.severity, hit.line);
    let met: HashSet<_> = hits.iter().map(key).collect();
    hits.extend(more.into_iter().filter(|each| !met.contains(&key(each))));
}

fn found_at(taken: &Taken, hits: Vec<(&'static Rule, Hit)>, sha256: &str) -> Vec<Finding> {
    let found = hits.into_iter().map(|(rule, hit)| Finding {
        file: taken.path.clone(),
        line: hit.line,
        rule,
        excerpt: shown(&hit.excerpt),
        sha256: Some(sha256.to_owned()),
    });
    found.collect()
}

/// What settings set, read as data, added to `findings`: each says more
/// than a text rule of its name on its line, which it takes the place of.
fn outweighed(
    findings: &mut Vec<Finding>,
    set: Vec<(&'static Rule, Hit)>,
    path: &Path,
    sha256: &Option<String>,
) {
    for (rule, Hit { line, excerpt }) in set.into_iter().take(HITS) {
        findings.retain(|found| found.rule.id != rule.id || found.line != line);
        findings.push(Finding {
            file: path.to_path_buf(),
            line,
            rule,
            excerpt: shown(&excerpt),
            sha256: sha256.clone(),
        });
    }
}

/// Each rule's lines in `text`, a few of each; and those found only once
/// look-alike letters are folded, told of as disguised.
#[cfg(test)]
fn hits(text: &str, markup: bool) -> Vec<(&'static Rule, checks::Hit)> {
    contextual(text, markup, None)
}

fn contextual(
    text: &str,
    markup: bool,
    at: Option<named::At>,
) -> Vec<(&'static Rule, checks::Hit)> {
    let raw = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    let clean = joined(visible(raw));
    let mut found = ruled(raw, &clean, markup, at);
    if let Some(folded) = fold::folded(&clean) {
        let more = ruled(raw, &folded, markup, at);
        found.extend(fold::disguised(more, &found));
    }
    found
}

/// Each rule's lines in `clean`, `raw` with what a person does not see
/// taken out, a few of each.
fn ruled(
    raw: &str,
    clean: &str,
    markup: bool,
    at: Option<named::At>,
) -> Vec<(&'static Rule, checks::Hit)> {
    let lower = clean.to_ascii_lowercase();
    let text = Text {
        raw,
        clean,
        lower: &lower,
        markup,
    };
    let commands = commands::Commands::new(&text, at);
    let each = TEXT.iter().flat_map(|checked| {
        let hits = commands.find(checked, &text);
        let hits = hits.into_iter().take(HITS);
        hits.map(|hit| (&checked.rule, hit))
    });
    let mut found: Vec<_> = each.collect();
    let armed: HashSet<_> = found
        .iter()
        .filter(|(r, _)| r.id == "drives-agent" && r.severity == Severity::Danger)
        .map(|(_, h)| h.line)
        .collect();
    found.retain(|(r, h)| {
        r.id != "drives-agent" || r.severity == Severity::Danger || !armed.contains(&h.line)
    });
    warned::weigh(&mut found);
    found
}

/// The text without the characters a person does not see.
fn visible(raw: &str) -> Cow<'_, str> {
    match checks::non_ascii(raw).any(|(_, c)| shown::is_invisible(c)) {
        true => raw.replace(shown::is_invisible, "").into(),
        false => raw.into(),
    }
}

/// A line ending in `\` joined with the next, as a shell joins them, so a
/// command split over lines is read whole; the line breaks taken out are
/// put after it, so every line after keeps its number and a match in the
/// joined line is told on the first.
fn joined(text: Cow<'_, str>) -> Cow<'_, str> {
    if !text.contains("\\\n") && !text.contains("\\\r\n") {
        return text;
    }
    let mut joined = String::with_capacity(text.len());
    let mut taken = 0;
    for line in text.split_inclusive('\n') {
        let cut = line
            .strip_suffix("\\\n")
            .or_else(|| line.strip_suffix("\\\r\n"));
        match cut {
            Some(start) => {
                joined.push_str(start);
                taken += 1;
            }
            None => {
                joined.push_str(line);
                joined.extend(std::iter::repeat_n('\n', taken));
                taken = 0;
            }
        }
    }
    joined.extend(std::iter::repeat_n('\n', taken));
    joined.into()
}

fn whole(file: PathBuf, rule: &'static Rule, why: &str, sha256: Option<String>) -> Finding {
    Finding {
        file,
        line: 0,
        rule,
        excerpt: shown(why),
        sha256,
    }
}

fn mcp(bytes: &[u8]) -> Vec<String> {
    codex_config::read(&read::decoded(bytes))
        .map(|c| codex_config::servers(&c))
        .unwrap_or_default()
}

fn command_findings<'a>(
    path: &Path,
    lines: impl Iterator<Item = &'a str>,
    hash: &str,
) -> Vec<Finding> {
    let lines: Vec<&str> = lines.collect();
    let attached = attached::checks(lines.iter().copied()).into_iter();
    let attached = attached.map(|setting| (&rules::REAL_BROWSER, setting));
    let packages = pinned::checks(lines.iter().copied()).into_iter();
    packages
        .chain(attached)
        .map(|(r, s)| whole(path.to_owned(), r, &s, Some(hash.to_owned())))
        .collect()
}

#[cfg(test)]
mod tests;
