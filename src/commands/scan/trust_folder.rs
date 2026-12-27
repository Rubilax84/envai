//! `envai scan --trust <folder>`: what of a folder, such as a plugin's, keeps
//! an agent from starting here, shown whole and asked of once.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};

use super::super::app::App;
use super::super::{run, strict};
use super::judging::{Starting, settings};
use super::{profile_of, untrusted};
use crate::core::agent::AgentKind;
use crate::core::scan::opinion;
use crate::core::scan::settings::Choice;
use crate::core::scan::{self, Finding, Held, Trusted, Update, Uses};
use crate::core::watch::at_start;
use crate::ui::scan as said;

/// The files of `folder` that keep an agent from starting here, all shown
/// and asked of once: a plugin holds more than a person would name one by
/// one. Read as a start reads them, so what is shown is what stops it. The
/// others are not trusted: a danger the rules learn to see later is told.
pub fn trust_folder(app: &App, folder: &Path) -> Result<()> {
    let home = app.home();
    let real = folder.canonicalize()?;
    // Read once: that they cannot be is said once too.
    let is_judged = settings(app).judge != Choice::Off;
    let mut in_the_way = InTheWay::default();
    for (agent, profile) in reading(app)? {
        in_the_way.of_start(app, agent, &profile, &real, is_judged);
    }
    let InTheWay {
        files,
        unread,
        linked,
        uses,
        updates,
        is_read,
    } = in_the_way;
    // Before anything is asked: what is kept of a plugin is what was read.
    let held = Held::of(files.keys().map(PathBuf::as_path));
    for (root, update) in &updates {
        println!("{}", said::updated(root, update, home));
    }
    let mut covered = Vec::new();
    for (file, found) in &files {
        // Told of by their name, where all that is in them was shown before:
        // not what they lead to, nor what a judge may have said since.
        let is_known = |it: &Finding| {
            let of_judge = [&opinion::JUDGE_MALICIOUS, &opinion::JUDGE_SUSPICIOUS];
            !scan::is_of_what_it_leads_to(it.rule) && of_judge.iter().all(|by| by.id != it.rule.id)
        };
        let is_same = updates.values().any(|update| update.same.contains(file));
        if is_same && found.iter().all(is_known) {
            covered.push(file);
            continue;
        }
        let found: Vec<&Finding> = found.iter().collect();
        let mut lines = said::of_file(&found, home);
        // Under its name: what uses it matters before what is in it.
        lines.splice(1..1, uses.get(file).and_then(|uses| said::used(uses, home)));
        println!("{}", lines.join("\n"));
    }
    if !covered.is_empty() {
        println!("{}", said::covered(covered, home));
    }
    if !unread.is_empty() {
        println!("{}", said::not_trustable(&unread, home));
    }
    if !linked.is_empty() {
        println!("{}", said::linked(&linked, home));
    }
    let still = !unread.is_empty() || !linked.is_empty();
    if files.is_empty() {
        if !still {
            println!("{}", said::nothing_stops(&real, is_read, home));
        }
        return Ok(());
    }
    let on_disk: BTreeSet<PathBuf> = files.keys().map(|file| scan::on_disk(file)).collect();
    let question = said::question_of(on_disk.len(), &real, still, home);
    let yes = cliclack::confirm(question)
        .initial_value(false)
        .interact()?;
    if !yes {
        println!("{}", said::untouched(&real, home));
        return Ok(());
    }
    // As they were read and shown, whatever they hold by now.
    let mut as_shown = Vec::with_capacity(files.len());
    for (file, found) in files {
        let read: BTreeSet<String> = found.into_iter().filter_map(|it| it.sha256).collect();
        let mut read = read.into_iter();
        match (read.next(), read.next()) {
            (Some(sha256), None) => as_shown.push((file, sha256)),
            _ => bail!(said::changed_meanwhile(&file, home)),
        }
    }
    Trusted::trust_used(&app.paths.config_dir, &as_shown, &uses, &held)?;
    println!("{}", said::trusted_in(on_disk.len(), &real, home));
    Ok(())
}

/// Every agent that may read a folder: each with the profile it takes here,
/// and with every other one. The profile a folder lies in may leave it alone
/// where another links to it, or runs what is in it.
pub fn reading(app: &App) -> Result<Vec<(AgentKind, Profiled)>> {
    let mut reading = Vec::new();
    for agent in AgentKind::ALL {
        let home = profile_of(app, agent, None)?;
        reading.push((agent, Profiled { name: None, home }));
    }
    for profile in app.profiles()?.list {
        let is_met = |(_, it): &(AgentKind, Profiled)| it.home == profile.home;
        if !reading.iter().any(is_met) {
            let profiled = Profiled {
                name: Some(profile.name),
                home: profile.home,
            };
            reading.push((profile.agent, profiled));
        }
    }
    Ok(reading)
}

pub struct Profiled {
    name: Option<String>,
    pub home: PathBuf,
}

/// Whether two agents that read a file found the same in it.
pub fn is_same(one: &Finding, other: &Finding) -> bool {
    let of = |it: &Finding| (it.line, it.rule.id, it.excerpt.clone());
    one.file == other.file && one.sha256 == other.sha256 && of(one) == of(other)
}

/// What of a folder keeps the agents from starting.
#[derive(Default)]
struct InTheWay {
    /// All that was found in each file that does, its cautions too: the
    /// file is trusted as a whole.
    files: BTreeMap<PathBuf, Vec<Finding>>,
    /// Without bytes that could be trusted.
    unread: Vec<Finding>,
    /// Files elsewhere that a link in the folder leads to.
    linked: BTreeSet<PathBuf>,
    /// How each file in the way is used: the same file may only lie there in
    /// one version of a plugin, and be run in the next.
    uses: BTreeMap<PathBuf, Uses>,
    /// What each plugin did since a person trusted another version of it.
    updates: BTreeMap<PathBuf, Update>,
    /// An agent reads something of the folder at all.
    is_read: bool,
}

impl InTheWay {
    fn of_start(
        &mut self,
        app: &App,
        agent: AgentKind,
        profile: &Profiled,
        folder: &Path,
        is_judged: bool,
    ) {
        let starting = Starting {
            agent,
            profile: &profile.home,
            cwd: &app.cwd,
            args: &[],
        };
        let mut report = untrusted(app, &starting);
        let config_dir = &app.paths.config_dir;
        if is_judged {
            let trusted = Trusted::load(config_dir);
            let judged = opinion::kept(&report.read, &trusted, config_dir);
            report.add_untrusted(judged.found, &trusted);
        }
        let config = match agent.agent().is_managed() {
            true => run::config_of(app, profile.name.as_deref()).unwrap_or_default(),
            false => None,
        };
        let is_strict = strict::is_here(app, config.as_ref());
        if !is_strict {
            report = at_start::eased(report, &profile.home);
        }
        let found = report.findings.iter().map(|it| &it.file);
        let mut met = report.read.iter().chain(found);
        self.is_read |= met.any(|file| file.starts_with(folder));
        let unread: HashSet<PathBuf> = match is_strict {
            true => report.unread().map(|it| it.file.clone()).collect(),
            false => HashSet::new(),
        };
        let dangers = report.dangers().map(|it| it.file.clone());
        let stops: HashSet<PathBuf> = dangers.chain(unread).collect();
        let ties = &report.ties;
        let linked = stops.iter().filter(|file| !file.starts_with(folder));
        let linked = linked.filter(|file| ties.is_linked_from(folder, file));
        self.linked.extend(linked.map(|file| scan::on_disk(file)));
        for file in stops.iter().filter(|file| file.starts_with(folder)) {
            let more = ties.uses(&scan::on_disk(file));
            let uses = self.uses.entry(file.clone()).or_default();
            uses.by.extend(more.by);
            uses.ways.extend(more.ways);
            uses.given.extend(more.given);
        }
        let updates = std::mem::take(&mut report.updates).into_iter();
        for (root, update) in updates.filter(|(_, update)| !update.is_quiet()) {
            if root.starts_with(folder) || folder.starts_with(&root) {
                match self.updates.entry(root) {
                    Entry::Occupied(mut met) => met.get_mut().append(update),
                    Entry::Vacant(new) => drop(new.insert(update)),
                }
            }
        }
        for found in report.findings {
            // Of a folder around it that was not read to its end, nothing
            // is known in it either.
            let is_around = folder.starts_with(&found.file) && found.sha256.is_none();
            let is_here = found.file.starts_with(folder) || is_around;
            if !is_here || !stops.contains(&found.file) {
                continue;
            }
            let known = match found.sha256 {
                Some(_) => self.files.entry(found.file.clone()).or_default(),
                None => &mut self.unread,
            };
            // Several agents may read it, and find the same.
            if !known.iter().any(|it| is_same(it, &found)) {
                known.push(found);
            }
        }
    }
}
