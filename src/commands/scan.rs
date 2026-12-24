//! What an agent would read as instructions, read before it starts: a
//! danger keeps it from starting until a person trusts the file as it is.
//! `envai scan` shows the same, and trusts a file for a person at the
//! terminal, never for an agent.

use std::ffi::OsString;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{Context, Result, bail};

use super::app::App;
use super::ask::a_person;
use super::strict::Asked;
use super::{autorun, exposure, holding, outside, run, strict, watch};
use crate::core::agent::AgentKind;
use crate::core::git;
use crate::core::identity::SystemLogins;
use crate::core::scan::choose::{self, Ground};
use crate::core::scan::judge::Model;
use crate::core::scan::opinion::{self, Budget};
use crate::core::scan::readme::Readmes;
use crate::core::scan::settings::{Choice, Key, Settings};
use crate::core::scan::told::{self, Noting};
use crate::core::scan::{self, Bases, Finding, Report, Trusted};
use crate::core::watch::at_start;
use crate::ui::checking::Checking;
use crate::ui::scan as said;

mod views;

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
    let cautions = passed.cautions.len();
    if cautions > 0 {
        let title = agent.agent().title();
        let command = &passed.shown_by;
        let unjudged = passed.unjudged;
        eprintln!("{}", said::cautions(cautions, title, command, unjudged));
        if let Some(shown) = said::in_readmes(&passed.cautions, title, app.home()) {
            eprintln!("envai: {shown}");
        }
    } else if let Some(why) = said::rules_only(passed.unjudged_new) {
        eprintln!("envai: {why}");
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
    let report = untrusted(app, agent, profile, cwd, args);
    let auto = settings.judge == Choice::Auto;
    let asking = Asking {
        budget: Budget::LAUNCH,
        tell: auto,
        shown: Some(&checking),
    };
    let mut report = judged(app, &settings, agent, profile, report, asking);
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
    let mut report = untrusted(app, agent, &profile, &app.cwd, &[]);
    let config_dir = &app.paths.config_dir;
    let mut judging = None;
    if judge {
        let mut settings = Settings::read(config_dir)?;
        let tell = settings.judge == Choice::Auto;
        // Asked for by name, a judge that is off is found as on `auto`.
        if settings.judge == Choice::Off {
            settings.judge = Choice::Auto;
        }
        let asked = Instant::now();
        let asking = Asking {
            budget: Budget::ALL,
            tell,
            shown: None,
        };
        report = judged(app, &settings, agent, &profile, report, asking);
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

/// What the agent reads started in `cwd` with `args`, without what a
/// person trusts; the trust store is read once.
fn untrusted(app: &App, agent: AgentKind, profile: &Path, cwd: &Path, args: &[OsString]) -> Report {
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

/// How a judge is asked: within `budget`; the person told once that it was
/// (`tell`); and what it does shown on `shown` while it runs.
struct Asking<'a> {
    budget: Budget,
    tell: bool,
    shown: Option<&'a Checking>,
}

/// The report with the second opinion's findings added, as the settings
/// ask for: nothing more where the judge is off. Where it is on by default
/// (`tell`), a person at a terminal is told once that it asked.
fn judged(
    app: &App,
    settings: &Settings,
    agent: AgentKind,
    profile: &Path,
    report: Report,
    asking: Asking,
) -> Report {
    let Asking {
        budget,
        tell,
        shown: checking,
    } = asking;
    let logins = SystemLogins::here(app.home());
    let ground = Ground {
        home: app.home(),
        path: std::env::var_os("PATH"),
        logins: &logins,
    };
    let Some(picked) = choose::judge(settings, agent, profile, &ground) else {
        return report;
    };
    let config_dir = &app.paths.config_dir;
    let added = match picked {
        Ok(judge) => {
            let trusted = Trusted::load(config_dir);
            let read = &report.read;
            let stand_in = || choose::stand_in(&ground);
            let noting = Noting::new(&*judge);
            if let Some(checking) = checking {
                checking.judging(&judge.id());
            }
            let added = opinion::routed(
                &noting, &stand_in, read, &trusted, config_dir, profile, budget,
            );
            if let Some(checking) = checking {
                checking.stop();
            }
            if tell {
                tell_once(config_dir, &noting);
            }
            added
        }
        Err(why) => vec![opinion::unavailable(profile, &why)],
    };
    let mut report = report;
    report.findings.extend(added);
    report
}

/// The person at the terminal told, the first time a judge on by default
/// was asked anything, who it is and how to turn it off.
fn tell_once(config_dir: &Path, noting: &Noting) {
    let terminal = std::io::stderr().is_terminal();
    if terminal && noting.was_asked() && !told::is_told(config_dir) {
        eprintln!("{}", said::judge_on(&noting.id()));
        let _ = told::told(config_dir);
    }
}

/// The scan's settings for a run that goes on whatever they are: where they
/// cannot be read no judge is asked, and the person is told.
pub(super) fn settings(app: &App) -> Settings {
    let (settings, why) = Settings::or_off(&app.paths.config_dir);
    if let Some(why) = why {
        eprintln!("envai: no judge is asked, as its settings are not known: {why:#}");
    }
    settings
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
        trust_file(app, &app.cwd.join(file))?;
    }
    Ok(())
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
            Trusted::trust(&app.paths.config_dir, &real, &sha256)?;
            println!("{}", said::trusted(&real, home));
        }
        false => println!("{}", said::untouched(&real, home)),
    }
    Ok(())
}
