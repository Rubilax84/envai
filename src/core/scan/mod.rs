//! Reads what an agent will load as instructions (its rules, skills,
//! agents, commands, settings with hooks, and the scripts skills carry)
//! for what makes an agent run a stranger's program, send a secret away or
//! keep something from the person. Nothing read is ever run.

mod agent_call;
mod approvals;
mod archives;
mod attached;
pub mod autorun;
mod canary;
mod ceiling;
mod checks;
pub mod choose;
pub mod cli;
pub(crate) mod codex_config;
mod commands;
pub mod exposure;
mod fetched;
mod fold;
mod follow;
mod frontmatter;
mod hashes;
mod itself;
pub mod judge;
pub mod last_said;
mod local;
mod members;
mod memo;
mod mixed;
mod named;
pub mod opinion;
mod pinned;
mod places;
mod prose;
mod read;
mod rules;
mod runs;
mod scratch;
mod secret_words;
mod secrets;
mod seen;
mod servers;
pub mod settings;
mod settings_keys;
mod shell;
mod shells;
mod shown;
mod similar;
mod source;
pub mod store;
pub mod told;
mod trust;
mod walk;
mod zip;

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

pub use hashes::Hashes;
pub use named::Bases;
pub use places::{BELOW, Named, Place, below, beyond, given, in_folders, managed, under};
pub use read::{sha256, sha256_of_file};
pub use rules::{
    BROKEN_SERVERS, LOADER_ENV, NOT_A_FILE, NOT_ALL_LISTED, OPAQUE, RUNS_UNREAD, Rule, SKIPPED,
    STOPPED, Severity, TEXT, UNOPENED, UNREADABLE,
};
pub use shown::{escaped, shown};
pub use trust::{AsTrusted, Listed, Trusted, path_key, path_of};

use checks::{Hit, Text};
use follow::{Followed, Lead};
use read::Content;
use shells::Shells;

use walk::{Kind, LIMITS, Limits, Taken};

/// How many times one rule is told of in one file: the file is trusted or
/// not as a whole.
const HITS: usize = 5;

/// The most threads the files are read on.
const THREADS: usize = 8;
/// How many steps from the places are followed: an import of an import of
/// an import… (Claude follows four).
const HOPS: usize = 5;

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
    /// Without what a person trusts.
    pub fn untrusted(self, trusted: &Trusted) -> Self {
        let mut findings = self.findings;
        findings.retain(|found| !trusted.trusts(&found.file, found.sha256.as_deref()));
        Self { findings, ..self }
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
    let hashes = Hashes::load(config_dir);
    let report = scan_within(places, bases, LIMITS, &hashes);
    // Only a cache: without it, the next run hashes again.
    let _ = hashes.save(config_dir);
    report
}

fn scan_within(places: &[Place], bases: &Bases, limits: Limits, hashes: &Hashes) -> Report {
    let mut report = Report::default();
    let mut taken: HashSet<PathBuf> = HashSet::new();
    let mut importing: HashSet<PathBuf> = HashSet::new();
    let mut ran = Ran::default();
    let mut places = places.to_vec();
    let mut blocked = HashSet::new();
    let mut server_scripts = HashSet::new();
    let mut scripts = HashSet::new();
    for _ in 0..=HOPS {
        let started = Instant::now();
        let walked = walk::walk(&places, limits);
        report.took.finding += started.elapsed();
        let findings = &mut report.findings;
        let unreadable = walked.unreadable.into_iter();
        findings
            .extend(unreadable.map(|(file, why)| {
                whole(file, &UNOPENED, &format!("cannot be read: {why}"), None)
            }));
        let not_files = walked
            .not_files
            .into_iter()
            .filter(|file| taken.insert(file.clone()));
        for file in not_files {
            ran.not_text.insert(file.clone(), None);
            findings.push(whole(file, &NOT_A_FILE, NOT_A_FILE.why, None));
        }
        let why = format!("stopped after {} files and folders", limits.files);
        findings.extend(
            walked
                .stopped
                .into_iter()
                .map(|place| whole(place, &STOPPED, &why, None)),
        );
        let skipped = walked.skipped.into_iter();
        findings.extend(skipped.map(|folder| whole(folder, &SKIPPED, SKIPPED.why, None)));
        let files: Vec<Taken> = walked
            .files
            .into_iter()
            .filter(|file| taken.insert(file.path.clone()))
            .collect();
        let mut leads = Vec::new();
        let started = Instant::now();
        let inspected = inspect_all(&files, bases, &importing, hashes);
        report.took.checking += started.elapsed();
        for (file, each) in files.iter().zip(inspected) {
            if follow::settings(&file.path) || servers::is_config(&file.path) {
                report.references.extend(
                    each.leads
                        .iter()
                        .map(|lead| (lead.path.clone(), file.path.clone())),
                );
            }
            server_scripts.extend(each.server_scripts);
            report.findings.extend(each.findings);
            report.read.extend(each.text);
            if let Some((file, sha256)) = each.not_text {
                ran.not_text.insert(file, sha256);
            }
            for lead in each.leads {
                if lead.blocked.is_some() {
                    blocked.insert(lead.path);
                    continue;
                }
                if !lead.imports {
                    scripts.insert(lead.path.clone());
                }
                leads.push(lead);
            }
        }
        ran.running.extend(
            leads
                .iter()
                .filter(|lead| lead.runs)
                .map(|lead| lead.path.clone()),
        );
        places = next_places(leads, &taken, &mut importing);
        if places.is_empty() {
            break;
        }
    }
    report.findings.extend(ran.unread());
    report.read.retain(|path| !blocked.contains(path));
    for path in report.read.iter().filter(|p| server_scripts.contains(*p)) {
        if let Ok(bytes) = read::limited(path, read::LARGEST) {
            let text = read::decoded(&bytes);
            report
                .findings
                .extend(command_findings(path, text.lines(), &read::sha256(&bytes)));
        }
    }
    // A hook can run a file of any name, even one already found as prose.
    if !scripts.is_empty() {
        report.read.sort_by_key(|path| !scripts.contains(path));
    }
    report
}

/// That the folders below `project` were not all listed, and why.
pub fn not_all_listed(project: &Path, why: &dyn std::fmt::Display) -> Finding {
    let why = format!("{why}; the rest were not read");
    whole(project.to_path_buf(), &NOT_ALL_LISTED, &why, None)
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

/// Why a file that runs is told of.
const NOT_TEXT: &str = "is run, and is not text envai could read";

/// The files led to that were not read yet, once each; those imported are
/// marked to read their own imports.
fn next_places(
    leads: Vec<Lead>,
    taken: &HashSet<PathBuf>,
    importing: &mut HashSet<PathBuf>,
) -> Vec<Place> {
    let mut paths: Vec<PathBuf> = Vec::new();
    for lead in leads {
        if lead.imports {
            importing.insert(lead.path.clone());
        }
        if !taken.contains(&lead.path) && !paths.contains(&lead.path) {
            paths.push(lead.path);
        }
    }
    paths.into_iter().map(Place::File).collect()
}

/// What one file holds: what the rules found, whether it is text a judge
/// may read, and the files it leads to.
struct Inspected {
    server_scripts: Vec<PathBuf>,
    findings: Vec<Finding>,
    text: Option<PathBuf>,
    leads: Vec<Lead>,
    /// The file, where no rule read it as text, with its SHA-256 where it
    /// was taken.
    not_text: Option<(PathBuf, Option<String>)>,
}

/// Each file inspected, on as many threads as the computer has cores, up
/// to `THREADS`; in the order found.
fn inspect_all(
    files: &[Taken],
    bases: &Bases,
    importing: &HashSet<PathBuf>,
    hashes: &Hashes,
) -> Vec<Inspected> {
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    let inspected = |taken: &Taken| inspect(taken, bases, importing, hashes);
    in_order(files, cores.clamp(1, THREADS), inspected)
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

fn contents(taken: &Taken, hashes: &Hashes) -> Content {
    if taken.in_tree && archives::named(&taken.path) {
        return match read::limited(&taken.path, members::TOTAL as u64) {
            Ok(bytes) => Content::Archive(bytes),
            Err(_) => Content::UnreadableArchive,
        };
    }
    read::read(taken, hashes)
}

fn inspect(
    taken: &Taken,
    bases: &Bases,
    importing: &HashSet<PathBuf>,
    hashes: &Hashes,
) -> Inspected {
    let content = contents(taken, hashes);
    let path = &taken.path;
    let text = content.is_text().then(|| path.clone());
    let (followed, set) = match &content {
        Content::Text(bytes) => {
            let text = read::decoded(bytes);
            let imports = follow::imports(path) || importing.contains(path);
            let followed = follow::leads(path, &text, imports, bases);
            (followed, settings_keys::found(path, &text, bases))
        }
        Content::Servers(servers) => (follow::servers(path, &servers.commands, bases), Vec::new()),
        _ => (Followed::default(), Vec::new()),
    };
    let server_scripts = followed.server_scripts;
    let codex_commands = followed.codex_servers;
    let not_text = content.runs_unread();
    let (mut findings, sha256) = found_in(taken, content, Some(bases), codex_commands);
    outweighed(&mut findings, set, path, &sha256);
    let unread = followed.unread.into_iter().take(HITS);
    findings.extend(unread.map(|Hit { line, excerpt }| Finding {
        file: path.clone(),
        line,
        rule: &RUNS_UNREAD,
        excerpt: shown(&excerpt),
        sha256: sha256.clone(),
    }));
    let blocked = followed
        .leads
        .iter()
        .filter_map(|lead| Some((lead.blocked?, lead)));
    for (rule, lead) in blocked.take(HITS) {
        let led_to = lead.path.to_string_lossy();
        findings.push(whole(path.clone(), rule, &led_to, sha256.clone()));
    }
    Inspected {
        server_scripts,
        findings,
        text,
        leads: followed.leads,
        not_text: not_text.then(|| (path.clone(), sha256)),
    }
}

/// What a person names to trust, read as it is read in a folder of skills;
/// and the SHA-256 of what was read, where it could be.
pub fn scan_one(path: &Path) -> (Vec<Finding>, Option<String>) {
    let taken = Taken {
        path: path.to_path_buf(),
        kind: Kind::of(path),
        in_tree: true,
    };
    let content = contents(&taken, &Hashes::default());
    let shows = matches!(content, Content::Other);
    let (found, sha256) = found_in(&taken, content, None, None);
    // What only shows is trusted by its bytes too, where something runs it.
    let sha256 = match shows {
        true => sha256_of_file(path).ok(),
        false => sha256,
    };
    (found, sha256)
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
            if codex_config::is_config(&taken.path) {
                let commands = codex_commands.unwrap_or_else(|| mcp(&bytes));
                found.extend(command_findings(
                    &taken.path,
                    commands.iter().map(String::as_str),
                    &sha256,
                ));
            }
            if let Some(name) = similar::folder(&taken.path) {
                found.push(whole(at(), &rules::LOOK_ALIKE, &name, Some(sha256.clone())));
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
    let at = bases.map(|bases| named::At {
        bases,
        file: &taken.path,
        script: true,
        shells: Shells::here(),
    });
    let hits = contextual(&text, taken.kind == Kind::Markup, at);
    if hits.is_empty() {
        return Vec::new();
    }
    let approvals = bases.is_some_and(|bases| approvals::kept_in(&taken.path, bases));
    let found = hits.into_iter().map(|(rule, hit)| Finding {
        file: taken.path.clone(),
        line: hit.line,
        rule: match text.lines().nth(hit.line.saturating_sub(1)) {
            Some(line) if approvals => approvals::weighed(rule, line),
            _ => rule,
        },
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
