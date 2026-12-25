//! `envai copy`: an agent at work in a copy of the project, and what it
//! changed there looked at, taken into the project or dropped.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};
use std::time::SystemTime;

use anyhow::{Context, Result, bail};
use clap::Subcommand;

use super::app::App;
use super::{ask, outside, run, sealed, strict};
use crate::core::agent::AgentKind;
use crate::core::claude::usual_profile;
use crate::core::config::NestConfig;
use crate::core::confine;
use crate::core::copies::base::Change;
use crate::core::copies::holds::{self, Bounds};
use crate::core::copies::take::Verdict;
use crate::core::copies::{Changes, Copies, Copy, Order};
use crate::core::git;
use crate::core::nest::Nest;
use crate::core::profile::Kind;
use crate::ui::copies as said;

#[derive(Subcommand)]
pub enum CopyVerb {
    /// Copy this project and start an agent in the copy; everything after
    /// -- goes to it
    ///
    /// The copy has the project's commits and its files as they are now, and
    /// none that git ignores. It shares nothing with the project.
    Start {
        /// The agent to start: claude, codex or agy
        #[arg(long, default_value = "claude")]
        agent: AgentKind,
        /// The profile, by default the one that starts in this folder
        #[arg(long)]
        profile: Option<String>,
        /// Start only where the project is out of the agent's reach, now and
        /// whenever the copy is opened again; Claude alone, on a profile that
        /// is strict whole
        #[arg(long)]
        sealed: bool,
        #[arg(last = true)]
        args: Vec<OsString>,
    },
    /// Start the agent again in a copy made before
    Open {
        /// The copy, by default this project's only one
        name: Option<String>,
        #[arg(last = true)]
        args: Vec<OsString>,
    },
    /// Show every copy
    List,
    /// Show what changed in a copy and is not taken yet
    Diff {
        /// The copy, by default this project's only one
        name: Option<String>,
        /// Only these files or folders of the project
        #[arg(long, value_name = "PATH", num_args = 1..)]
        only: Vec<PathBuf>,
    },
    /// Take what changed in a copy into the project; asks at the terminal
    Take {
        /// The copy, by default this project's only one
        name: Option<String>,
        /// Only these files or folders of the project
        #[arg(long, value_name = "PATH", num_args = 1..)]
        only: Vec<PathBuf>,
    },
    /// Move a copy to the Trash, with what was not taken from it
    Drop {
        /// The copy, by default this project's only one
        name: Option<String>,
        #[arg(long, short)]
        yes: bool,
    },
}

pub fn run(app: &App, verb: CopyVerb) -> Result<()> {
    let copies = Copies::of(&app.paths, std::env::vars_os());
    let one = |name: Option<String>| copies.one(name.as_deref(), project_of(&app.cwd));
    match verb {
        CopyVerb::Start {
            agent,
            profile,
            sealed,
            args,
        } => start(app, &copies, agent, profile.as_deref(), sealed, &args),
        CopyVerb::Open { name, args } => work_in(app, &one(name)?, &args),
        CopyVerb::List => {
            println!(
                "{}",
                said::list(&copies.list()?, app.home(), SystemTime::now())
            );
            Ok(())
        }
        CopyVerb::Diff { name, only } => diff(one(name)?, &only),
        CopyVerb::Take { name, only } => take(app, one(name)?, &only),
        CopyVerb::Drop { name, yes } => drop(app, one(name)?, yes),
    }
}

/// The repository the person is in, or the folder itself.
fn project_of(cwd: &Path) -> &Path {
    git::root_of(cwd).unwrap_or(cwd)
}

fn start(
    app: &App,
    copies: &Copies,
    agent: AgentKind,
    profile: Option<&str>,
    sealed: bool,
    args: &[OsString],
) -> Result<()> {
    if sealed {
        sealed::refuse_agent(agent)?;
    }
    let Some(project) = git::root_of(&app.cwd) else {
        bail!("only a git repository can be copied, and this folder is in none")
    };
    if !confine::can_hold(project, app.home()) {
        bail!(
            "this repository holds everything you have: start in a project ({})",
            project.display()
        )
    }
    refuse_loosening(agent, args)?;
    let order = Order {
        project: project.into(),
        inside: app.cwd.strip_prefix(project)?.into(),
        agent,
        profile: profile_for(app, agent, profile)?,
        sealed,
    };
    match sealed {
        true => sealed::refuse_to_make(app, copies, &order, args)?,
        false => sealed::refuse_whole_unsealed(app, agent, &order.profile)?,
    }
    if let Some(told) = said::tidied(&copies.tidy()?, app.home()) {
        eprintln!("{told}");
    }
    let (copy, left) = copies.make(order)?;
    eprintln!("{}", said::made(&copy, &left, app.home()));
    work_in(app, &copy, args)
}

/// The name of the profile the agent has in this folder. The copy lies where
/// no folder's rule holds, so it is named to the agent started there.
fn profile_for(app: &App, agent: AgentKind, name: Option<&str>) -> Result<String> {
    let home = match agent.outside() {
        Some(outside) => {
            outside::ready(agent, app.home())?;
            let of_folder = app.place_of(agent)?.map(|place| place.profile);
            match name {
                Some(_) => outside::profile_of(app, agent, name)?,
                None => of_folder
                    .or_else(|| app.named_by(agent))
                    .unwrap_or_else(|| outside.usual_profile(app.home())),
            }
        }
        None if name.is_some() || app.place()?.is_some() || app.named_by(agent).is_some() => {
            run::profile_of(app, name)?
        }
        None => usual_profile(app.home()),
    };
    strict::refuse_stranger(app, agent, &home)?;
    let profiles = app.profiles()?;
    let Some(profile) = profiles.at(&home) else {
        bail!(
            "{} was never started here, so there is no profile to copy for",
            agent.agent().title()
        )
    };
    if profile.kind == Kind::Own {
        bail!(
            "{} is kept in this folder's .envai and works in no other. Name another with --profile",
            profile.name
        )
    }
    Ok(profile.name.clone())
}

fn refuse_loosening(agent: AgentKind, args: &[OsString]) -> Result<()> {
    if let Some(loose) = holds::loosened(holds::of(agent), args) {
        bail!(
            "{loose} could let {} out of the copy, so it is not passed on",
            agent.agent().title()
        )
    }
    Ok(())
}

/// The agent in the copy, until it ends; then what it changed. A sealed copy
/// is never opened in another way.
fn work_in(app: &App, copy: &Copy, args: &[OsString]) -> Result<()> {
    refuse_loosening(copy.about.agent, args)?;
    let start = copy.start()?;
    let ended = match copy.about.sealed {
        true => {
            let claude = sealed::ready(app, copy, start, args)?;
            eprintln!("{}", said::sealed());
            claude.session(app, args)
        }
        false => Ok(kept(app, copy, &start, args)?),
    };
    eprintln!("{}", said::after(copy, &copy.changes()?));
    match ended?.code() {
        Some(0) => Ok(()),
        code => std::process::exit(code.unwrap_or(1)),
    }
}

/// The agent, kept in the copy as far as it can be. envai starts itself for
/// it, so the start is checked as any other.
fn kept(app: &App, copy: &Copy, start: &Path, args: &[OsString]) -> Result<ExitStatus> {
    let agent = copy.about.agent;
    sealed::refuse_whole_unsealed(app, agent, &copy.about.profile)?;
    let keeper = holds::of(agent);
    let bounds = Bounds {
        copy: &copy.work,
        project: &copy.about.project,
    };
    eprintln!("envai: {}", keeper.holds(&bounds));
    for opened in opened(app, copy, start)? {
        eprintln!("{}", said::opened(&opened));
    }
    let envai = std::env::current_exe().context("cannot tell where envai itself is")?;
    Command::new(envai)
        .args(["run", "--agent", agent.agent().command()])
        .args(["--profile", &copy.about.profile, "--"])
        .args(keeper.args(&bounds))
        .args(args)
        .current_dir(start)
        .status()
        .with_context(|| format!("cannot start {}", agent.agent().title()))
}

/// What the copy's own settings, which Claude adds to envai's, open besides.
fn opened(app: &App, copy: &Copy, start: &Path) -> Result<Vec<String>> {
    if copy.about.agent != AgentKind::Claude {
        return Ok(Vec::new());
    }
    let home = app.profiles()?.named(&copy.about.profile)?.home.clone();
    let nest = Nest::on_profile(&copy.work, &home, &app.paths);
    let config = NestConfig::default();
    Ok(confine::opened(&nest, &config, start, &[]))
}

fn diff(mut copy: Copy, only: &[PathBuf]) -> Result<()> {
    let changes = copy.changes()?;
    let chosen = chosen(&changes, only)?;
    println!("{}", said::changes(&rows(&copy, &chosen)?, &changes));
    if chosen.is_empty() {
        return Ok(());
    }
    let paths: Vec<PathBuf> = match only {
        [] => Vec::new(),
        _ => chosen.iter().map(|change| change.path.clone()).collect(),
    };
    println!("\n{}", said::diff(&copy.diff(&changes, &paths)?));
    if only.is_empty() && ask::at_terminal() {
        copy.saw(&changes)?;
    }
    Ok(())
}

fn take(app: &App, mut copy: Copy, only: &[PathBuf]) -> Result<()> {
    ask::a_person(
        "what an agent changed in a copy is taken by a person: run envai copy take at a terminal",
    )?;
    let changes = copy.changes()?;
    let chosen = chosen(&changes, only)?;
    let rows = rows(&copy, &chosen)?;
    println!("{}", said::changes(&rows, &changes));
    if let Some(why) = said::untakeable(&rows) {
        bail!("nothing was taken. {why}")
    }
    let is_ready = |(_, verdict): &&(&Change, Verdict)| *verdict == Verdict::Ready;
    let ready = rows.iter().filter(is_ready).count();
    if ready == 0 {
        println!("There is nothing to take");
        return Ok(());
    }
    if !copy.is_seen(&changes) {
        println!("{}", said::unseen(&copy));
    }
    if !ask::confirmed("copy take", &said::question(&copy, ready, app.home()))? {
        println!("Nothing was changed");
        return Ok(());
    }
    // Those the project has already go along: they are no change any more.
    let taken: Vec<Change> = rows.iter().map(|(change, _)| (*change).clone()).collect();
    copy.take(&taken)?;
    println!("{}", said::taken(&copy, ready, app.home()));
    Ok(())
}

fn drop(app: &App, copy: Copy, yes: bool) -> Result<()> {
    if !yes {
        // One whose folder is gone, or that git cannot read, can be dropped.
        let untaken = copy.changes().ok().map(|changes| changes.list.len());
        if !ask::confirmed("copy drop", &said::drop_question(&copy, untaken))? {
            println!("Nothing was changed");
            return Ok(());
        }
    }
    let name = copy.name.clone();
    let moved = copy.drop(&app.paths.places.trash)?;
    println!("{}", said::dropped(&name, moved.as_deref(), app.home()));
    Ok(())
}

fn rows<'a>(copy: &Copy, chosen: &[&'a Change]) -> Result<Vec<(&'a Change, Verdict)>> {
    let verdicts = copy.verdicts(chosen)?;
    Ok(chosen.iter().copied().zip(verdicts).collect())
}

/// Those at or under one of `only`, or all where none is named. A name that
/// finds nothing is an error: it may be a slip.
fn chosen<'a>(changes: &'a Changes, only: &[PathBuf]) -> Result<Vec<&'a Change>> {
    for named in only {
        if !changes.list.iter().any(|one| one.path.starts_with(named)) {
            bail!("nothing changed at {} in the copy", named.display())
        }
    }
    let under = |change: &&Change| only.iter().any(|named| change.path.starts_with(named));
    let all = changes.list.iter();
    Ok(all.filter(|one| only.is_empty() || under(one)).collect())
}
