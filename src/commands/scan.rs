//! What an agent would read as instructions, read before it starts: a
//! danger keeps it from starting until a person trusts the file as it is.
//! `envai scan` shows the same, and trusts a file for a person at the
//! terminal, never for an agent.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{Context, Result, bail};

use super::app::App;
use super::ask::a_person;
use super::strict::Asked;
use super::{autorun, exposure, holding, outside, run, strict, watch};
use crate::core::agent::AgentKind;
use crate::core::fsutil::real;
use crate::core::git;
use crate::core::scan::opinion::{self, Budget};
use crate::core::scan::readme::Readmes;
use crate::core::scan::settings::{Choice, Key, Settings};
use crate::core::scan::{self, Bases, Finding, Report, Trusted};
use crate::core::watch::at_start;
use crate::ui::checking::Checking;
use crate::ui::scan as said;

mod judging;
mod views;

use judging::{Asking, Judged, Starting, judged};
pub(super) use judging::{ground, settings};
pub use views::{judge_preview, list_trusted};

/// What the check before a start lets pass, and is only told.
pub struct Passed {
    /// What only needs a look.
    pub cautions: Vec<Finding>,
    /// The command that shows them.
    pub shown_by: String,
    /// How many files only the rules read; counted where there are cautions.
    pub unjudged: usize,
    /// Those of them that nobody was told of yet.
    pub unjudged_new: usize,
    /// Why nobody may be sent them, where a profile keeps them back.
    pub kept_back: Option<String>,
}

/// Stops before `agent` starts in `cwd` with `profile` and `args` while
/// what it would read holds a danger nobody trusted; tells of what only
/// needs a look.
/// In a strict folder, what could not be read through stops it as well.
pub fn guard(
    app: &App,
    asked: &Asked,
    agent: AgentKind,
    profile: &Path,
    cwd: &Path,
    args: &[OsString],
) -> Result<()> {
    let passed = passed(app, asked, agent, profile, cwd, args)?;
    let title = agent.agent().title();
    let cautions = passed.cautions.len();
    if cautions > 0 {
        let command = &passed.shown_by;
        let unjudged = passed.unjudged;
        eprintln!("{}", said::cautions(cautions, title, command, unjudged));
        if let Some(shown) = said::in_readmes(&passed.cautions, title, app.home()) {
            eprintln!("envai: {shown}");
        }
    } else if let Some(why) = said::rules_only(passed.unjudged_new) {
        eprintln!("envai: {why}");
    }
    if let Some(why) = &passed.kept_back {
        eprintln!("envai: {}", said::kept_back(title, why));
    }
    Ok(())
}

/// The check of `guard`, with what it lets pass given back, not told.
fn passed(
    app: &App,
    asked: &Asked,
    agent: AgentKind,
    profile: &Path,
    cwd: &Path,
    args: &[OsString],
) -> Result<Passed> {
    watch::check(app);
    let title = agent.agent().title();
    let checking = Checking::start(title);
    let settings = settings(app);
    let starting = Starting {
        agent,
        profile,
        cwd,
        args,
    };
    let report = untrusted(app, &starting);
    let asking = Asking {
        budget: Budget::LAUNCH,
        by_default: settings.judge == Choice::Auto,
        shown: Some(&checking),
    };
    let Judged {
        mut report,
        by_default: auto,
        kept_back,
    } = judged(app, &settings, &starting, report, asking);
    checking.stop();
    if !asked.is_strict() {
        report = at_start::eased(report, profile);
    }
    let missed = if auto && report.findings.iter().any(|f| opinion::is_unseen(f.rule)) {
        report.findings.retain(|f| !opinion::is_unseen(f.rule));
        let config = &app.paths.config_dir;
        Some(opinion::missed(
            &report.read,
            &Trusted::load(config),
            config,
        ))
    } else {
        None
    };
    let unjudged_new = missed.map_or(0, |(_, new)| new);
    if report.findings.is_empty() {
        return Ok(Passed {
            cautions: Vec::new(),
            shown_by: String::new(),
            unjudged: 0,
            unjudged_new,
            kept_back,
        });
    }
    let unjudged = missed.map_or_else(|| unjudged(app, &report), |(all, _)| all);
    let dangers: Vec<&Finding> = report.dangers().collect();
    if !dangers.is_empty() {
        bail!(said::stopped(title, &dangers, app.home(), unjudged))
    }
    let unread: Vec<&Finding> = report.unread().collect();
    if asked.is_strict() && !unread.is_empty() {
        bail!(said::unread(title, &unread, app.home()))
    }
    // No danger is left, so the rest are cautions.
    Ok(Passed {
        cautions: report.findings,
        shown_by: command(app, agent, profile),
        unjudged,
        unjudged_new,
        kept_back,
    })
}

/// `envai scan --guard`, asked by the shell before it starts an agent where
/// envai uses no profile: the same check, on the profile the agent then
/// takes by itself (the one the terminal names, or its usual one), which is
/// given back.
pub fn guard_unmanaged(app: &App, agent: AgentKind, args: &[OsString]) -> Result<PathBuf> {
    let (profile, asked) = unmanaged(app, agent)?;
    guard(app, &asked, agent, &profile, &app.cwd, args)?;
    Ok(profile)
}

/// The check of `guard_unmanaged`, for a caller that tells of what passed in
/// its own words.
pub fn passed_unmanaged(app: &App, agent: AgentKind, args: &[OsString]) -> Result<Passed> {
    let (profile, asked) = unmanaged(app, agent)?;
    passed(app, &asked, agent, &profile, &app.cwd, args)
}

/// The profile the agent takes by itself, and what is asked of its start;
/// an error where it may start only through envai.
fn unmanaged(app: &App, agent: AgentKind) -> Result<(PathBuf, Asked)> {
    let usual = || agent.agent().usual_profile(app.home());
    let profile = app.named_by(agent).unwrap_or_else(usual);
    let asked = strict::refuse_unheld(app, agent, &app.cwd, None)?;
    if app.kept_by_terminal(agent)? {
        bail!(
            "the profile this terminal names starts only through envai, which holds it as \
             it is set: use envai run"
        )
    }
    Ok((profile, asked))
}

/// `envai scan`: what the agent of the profile reads here, or, with files
/// to trust, those trusted as they are now.
pub fn run(
    app: &App,
    agent: Option<AgentKind>,
    name: Option<&str>,
    trust: &[PathBuf],
    judge: bool,
) -> Result<()> {
    if !trust.is_empty() {
        return trust_files(app, trust);
    }
    let agent = agent_of(app, agent, name)?;
    let profile = profile_of(app, agent, name)?;
    let started = Instant::now();
    let starting = Starting {
        agent,
        profile: &profile,
        cwd: &app.cwd,
        args: &[],
    };
    let mut report = untrusted(app, &starting);
    let config_dir = &app.paths.config_dir;
    let mut judging = None;
    if judge {
        let mut settings = Settings::read(config_dir)?;
        let by_default = settings.judge == Choice::Auto;
        // Asked for by name, a judge that is off is found as on `auto`; one
        // a profile turned off here is not.
        if settings.judge == Choice::Off {
            settings.judge = Choice::Auto;
        }
        let asked = Instant::now();
        let asking = Asking {
            budget: Budget::ALL,
            by_default,
            shown: None,
        };
        let found = judged(app, &settings, &starting, report, asking);
        report = found.report;
        let kept_back = found.kept_back.iter();
        let kept_back = kept_back.map(|why| opinion::unavailable(&profile, why));
        report.findings.extend(kept_back);
        judging = Some(asked.elapsed());
    }
    let kept = opinion::kept(&report.read, &Trusted::load(config_dir), config_dir);
    if !judge {
        // What judges said before stands; `--judge` added it already.
        report.findings.extend(kept.found);
    }
    let config = match agent.agent().is_managed() {
        true => run::config_of(app, name).unwrap_or_default(),
        false => None,
    };
    if !strict::is_here(app, config.as_ref()) {
        report = at_start::eased(report, &profile);
    }
    let title = agent.agent().title();
    println!(
        "{}",
        said::listing(&report, title, app.home(), kept.unjudged)
    );
    println!("{}", said::coverage(&report, started.elapsed(), judging));
    let only = config
        .as_ref()
        .and_then(|config| config.allow_mcp.as_deref());
    let start = exposure::Start {
        agent,
        profile: &profile,
        cwd: &app.cwd,
        only,
    };
    println!("{}", exposure::listing(app, &start));
    let held = holding::listing(app, agent, &profile, config.as_ref());
    println!("{held}");
    println!("{}", autorun::listing(app, &app.cwd));
    match report.dangers().count() {
        0 => Ok(()),
        dangers => bail!(said::still(dangers)),
    }
}

/// The agent asked for, else the named profile's, else Claude.
fn agent_of(app: &App, agent: Option<AgentKind>, name: Option<&str>) -> Result<AgentKind> {
    Ok(match (agent, name) {
        (Some(agent), _) => agent,
        (None, Some(name)) => app.profiles()?.named(name)?.agent,
        (None, None) => AgentKind::Claude,
    })
}

/// The profile named, or the one used here; where envai uses none, the one
/// the agent takes by itself, as the shell then starts it without envai. A
/// list that cannot be read is an error: the folder may have another.
fn profile_of(app: &App, agent: AgentKind, name: Option<&str>) -> Result<PathBuf> {
    let found = match agent.agent().is_managed() {
        true => run::profile_of(app, name),
        false => outside::profile_of(app, agent, name),
    };
    match (found, name) {
        (Err(_), None) => {
            app.store.load()?;
            Ok(agent.agent().usual_profile(app.home()))
        }
        (found, _) => found,
    }
}

/// How many of the files `report` read no judge has looked at.
fn unjudged(app: &App, report: &Report) -> usize {
    let config_dir = &app.paths.config_dir;
    opinion::kept(&report.read, &Trusted::load(config_dir), config_dir).unjudged
}

/// The most files below the folder read as the project's instructions.
const BELOW_MOST: usize = 300;

/// What the agent reads as it starts, without what a person trusts; the
/// trust store is read once.
fn untrusted(app: &App, starting: &Starting) -> Report {
    let Starting {
        agent,
        profile,
        cwd,
        args,
    } = *starting;
    let instructions = agent.instructions();
    let named = instructions.named(args, cwd);
    let mut places = Vec::new();
    let mut short = Vec::new();
    for project in std::iter::once(cwd).chain(named.projects.iter().map(PathBuf::as_path)) {
        places.extend(instructions.instructions(profile, app.home(), project));
        let listed = |names: &[&str]| git::listed(project, names, BELOW_MOST, std::env::vars_os());
        let (below, why) = scan::below(listed);
        places.extend(below);
        short.extend(why.map(|why| scan::not_all_listed(project, &why)));
    }
    places.extend(named.places);
    let trusted = Trusted::load(&app.paths.config_dir);
    let bases = Bases {
        home: app.home().to_path_buf(),
        project: Some(cwd.to_path_buf()),
        dirs: vec![cwd.to_path_buf(), profile.to_path_buf()],
    };
    let mut report = scan::scan(&places, &bases, &app.paths.config_dir);
    if !short.is_empty() {
        report.ties.readmes.append(Readmes::new(true));
    }
    report.findings.extend(short);
    report.untrusted(&trusted)
}

/// `envai config scan-judge…`: the scan's own settings, the same for every
/// profile; false where `key` is none of them.
pub fn configure(app: &App, key: Option<&str>, value: Option<&str>) -> Result<bool> {
    let Some(key) = key.and_then(Key::named) else {
        return Ok(false);
    };
    let config_dir = &app.paths.config_dir;
    let mut settings = Settings::read(config_dir)?;
    match value {
        None => println!("{}", settings.get(key)),
        Some(value) => {
            settings.set(key, value)?;
            if key != Key::Judge || settings.judge == Choice::Off {
                a_person("changing this judge setting is for a person at the terminal")?;
            }
            settings.save(config_dir)?;
            println!("{} = {}", key.name(), settings.get(key));
        }
    }
    Ok(true)
}

/// What shows the same: `envai scan`, with the agent and the profile.
fn command(app: &App, agent: AgentKind, profile: &Path) -> String {
    let mut command = String::from("envai scan");
    if agent != AgentKind::Claude {
        command = format!("{command} {}", agent.agent().command());
    }
    let name = app.profiles().map(|found| found.name_at(profile));
    match name {
        Ok(name) if !name.is_empty() => format!("{command} --profile {}", scan::escaped(&name)),
        _ => command,
    }
}

/// Each file as it is now, asked of a person at the terminal: an agent
/// that runs envai has no terminal to answer from.
fn trust_files(app: &App, files: &[PathBuf]) -> Result<()> {
    a_person(said::NOT_A_PERSON)?;
    for file in files {
        let file = app.cwd.join(file);
        match file.is_dir() {
            true => trust_folder(app, &file)?,
            false => trust_file(app, &file)?,
        }
    }
    Ok(())
}

/// The files of `folder` that keep an agent from starting here, all shown
/// and asked of once: a plugin holds more than a person would name one by
/// one. Read as a start reads them, so what is shown is what stops it. The
/// others are not trusted: a danger the rules learn to see later is told.
fn trust_folder(app: &App, folder: &Path) -> Result<()> {
    let home = app.home();
    let real = folder.canonicalize()?;
    let mut in_the_way = InTheWay::default();
    for (agent, profile) in reading(app, folder, &real)? {
        in_the_way.of_start(app, agent, &profile, &real)?;
    }
    let InTheWay {
        files,
        unread,
        linked,
        is_read,
    } = in_the_way;
    for found in files.values() {
        let found: Vec<&Finding> = found.iter().collect();
        println!("{}", said::of_file(&found, home).join("\n"));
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
    Trusted::trust_for(&app.paths.config_dir, &as_shown, || Ok(()))?;
    println!("{}", said::trusted_in(on_disk.len(), &real, home));
    Ok(())
}

/// The agents that may read the folder at `given`, which is `folder` by its
/// real path: the one in whose profile it lies by either; else each with the
/// profile it takes here, and every other one, which may link to it.
fn reading(app: &App, given: &Path, folder: &Path) -> Result<Vec<(AgentKind, Profiled)>> {
    // As it was named, a link at its end not followed.
    let named = match (given.parent(), given.file_name()) {
        (Some(parent), Some(name)) => real(parent).join(name),
        _ => folder.to_path_buf(),
    };
    let known = app.profiles()?.list.into_iter().map(|profile| {
        let profiled = Profiled {
            name: Some(profile.name),
            home: profile.home,
        };
        (profile.agent, profiled)
    });
    let known: Vec<(AgentKind, Profiled)> = known.collect();
    let holds = |home: &Path| {
        let home = real(home);
        folder.starts_with(&home) || named.starts_with(&home)
    };
    let owner = known.iter().filter(|(_, profile)| holds(&profile.home));
    let depth = |home: &Path| home.components().count();
    if let Some(owner) = owner.max_by_key(|(_, profile)| depth(&profile.home)) {
        return Ok(vec![owner.clone()]);
    }
    let mut reading = Vec::new();
    for agent in AgentKind::ALL {
        let home = profile_of(app, agent, None)?;
        reading.push((agent, Profiled { name: None, home }));
    }
    for (agent, profile) in known {
        let is_met = |(_, it): &(AgentKind, Profiled)| it.home == profile.home;
        if !reading.iter().any(is_met) {
            reading.push((agent, profile));
        }
    }
    Ok(reading)
}

#[derive(Clone)]
struct Profiled {
    name: Option<String>,
    home: PathBuf,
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
    ) -> Result<()> {
        let starting = Starting {
            agent,
            profile: &profile.home,
            cwd: &app.cwd,
            args: &[],
        };
        let mut report = untrusted(app, &starting);
        let config_dir = &app.paths.config_dir;
        if settings(app).judge != Choice::Off {
            let judged = opinion::kept(&report.read, &Trusted::load(config_dir), config_dir);
            report.findings.extend(judged.found);
        }
        let config = match agent.agent().is_managed() {
            true => run::config_of(app, profile.name.as_deref()).unwrap_or_default(),
            false => None,
        };
        let is_strict = strict::is_here(app, config.as_ref());
        if !is_strict {
            report = at_start::eased(report, &profile.home);
        }
        self.is_read |= report.read.iter().any(|file| file.starts_with(folder));
        let unread: HashSet<PathBuf> = match is_strict {
            true => report.unread().map(|it| it.file.clone()).collect(),
            false => HashSet::new(),
        };
        let dangers = report.dangers().map(|it| it.file.clone());
        let stops: HashSet<PathBuf> = dangers.chain(unread).collect();
        let ties = &report.ties;
        let linked = stops.iter().filter(|file| !file.starts_with(folder));
        let linked = linked.filter(|file| ties.is_linked_from(folder, file));
        self.linked.extend(linked.cloned());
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
            let is_same = |it: &Finding| {
                (&it.file, it.line, it.rule.id, &it.excerpt)
                    == (&found.file, found.line, found.rule.id, &found.excerpt)
            };
            if !known.iter().any(is_same) {
                known.push(found);
            }
        }
        Ok(())
    }
}

fn trust_file(app: &App, file: &Path) -> Result<()> {
    let home = app.home();
    let real = file
        .canonicalize()
        .with_context(|| format!("cannot find {}", scan::escaped(&file.to_string_lossy())))?;
    if !real.is_file() {
        bail!("{} is not a file", scan::escaped(&real.to_string_lossy()))
    }
    let (mut found, sha256) = scan::scan_one(&real);
    let Some(sha256) = sha256 else {
        let why = found
            .first()
            .map_or("cannot be read", |found| found.excerpt.as_str());
        bail!("{} {why}", scan::escaped(&real.to_string_lossy()))
    };
    found.extend(opinion::cached(&real, &sha256, &app.paths.config_dir));
    match found.is_empty() {
        true => println!("{}", said::nothing_in(&real, home)),
        false => {
            let found: Vec<&Finding> = found.iter().collect();
            println!("{}", said::of_file(&found, home).join("\n"));
        }
    }
    let trusted = cliclack::confirm(said::question(&real, home))
        .initial_value(false)
        .interact()?;
    match trusted {
        true => {
            // What is packed in an archive is told of by a name of its own.
            let packed = found.into_iter().filter(|it| it.file != real);
            let packed = packed.filter_map(|it| Some((it.file, it.sha256?)));
            let files: Vec<_> = packed.chain([(real.clone(), sha256)]).collect();
            Trusted::trust_for(&app.paths.config_dir, &files, || Ok(()))?;
            println!("{}", said::trusted(&real, home));
        }
        false => println!("{}", said::untouched(&real, home)),
    }
    Ok(())
}
