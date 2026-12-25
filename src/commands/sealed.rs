//! `envai copy start --sealed`: a Claude in a copy only where the project is
//! out of its reach. Asked before there is a copy, of what git would put into
//! it, and of the copy before every start in it.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitStatus;

use anyhow::{Result, bail};

use super::app::App;
use super::run;
use super::strict::{listed, run_or_take_out, steps};
use crate::core::agent::AgentKind;
use crate::core::config::Key;
use crate::core::confine::{copied, of_project, outside};
use crate::core::copies::sealed::{Sealing, Unsealed};
use crate::core::copies::{Copies, Copy, Order, holds};
use crate::core::git;
use crate::core::nest::Nest;
use crate::core::scan::managed_files;
use crate::core::strictness::Strictness;

/// The Claude of a copy that was asked about, and may start. There is no
/// other way to one, so no start in a sealed copy leaves the question out.
/// The copy's bounds go with it in memory: `envai run` takes no word for
/// them, so nobody can start one that only says it is sealed.
pub struct Sealed {
    nest: Nest,
    start: PathBuf,
}

impl Sealed {
    pub fn session(&self, app: &App, args: &[OsString]) -> Result<ExitStatus> {
        run::session(app, &self.nest, &self.start, args)
    }
}

/// Codex and Antigravity are never kept from the project by envai.
pub fn refuse_agent(agent: AgentKind) -> Result<()> {
    match holds::of(agent).unsealable() {
        None => Ok(()),
        Some(why) => bail!("only Claude starts in a sealed copy. {why}"),
    }
}

/// A wholly strict Claude has only what envai itself hands it, and the bounds
/// of a copy that is not sealed are an argument like any other. Said before
/// there is a copy it could not start in.
pub fn refuse_whole_unsealed(app: &App, agent: AgentKind, profile: &str) -> Result<()> {
    if holds::of(agent).unsealable().is_some() {
        return Ok(());
    }
    let profiles = app.profiles()?;
    let Some(nest) = profiles.named(profile)?.nest(&app.cwd, &app.paths) else {
        return Ok(());
    };
    if !app.record(&nest)?.config.strict.is_whole() {
        return Ok(());
    }
    bail!(
        "{profile} is strict whole, and its Claude starts only in a sealed copy. Make one with:\n\n  \
         envai copy start --sealed --profile {profile}"
    )
}

/// Before the copy `order` asks for is made: of its settings, those the
/// project has now and git would copy.
pub fn refuse_to_make(app: &App, copies: &Copies, order: &Order, args: &[OsString]) -> Result<()> {
    let files = git::files(&order.project, std::env::vars_os())?;
    let cwd = order.project.join(&order.inside);
    let settings = copied(&order.project, &cwd, &files);
    let work = copies.place_for(&order.project);
    let nest = nest_of(app, &order.profile, &work, &order.project)?;
    let asked = Asked {
        nest: &nest,
        project: &order.project,
        settings: &settings,
        start: &work.join(&order.inside),
        args,
    };
    asked.refuse_open(app, "No copy was made")
}

/// The Claude of `copy`, before it starts in the copy's folder `start`.
pub fn ready(app: &App, copy: &Copy, start: PathBuf, args: &[OsString]) -> Result<Sealed> {
    let about = &copy.about;
    refuse_agent(about.agent)?;
    let nest = nest_of(app, &about.profile, &copy.work, &about.project)?;
    let asked = Asked {
        nest: &nest,
        project: &about.project,
        settings: &of_project(&nest, &start),
        start: &start,
        args,
    };
    asked.refuse_open(app, "Nothing was started")?;
    Ok(Sealed { nest, start })
}

fn nest_of(app: &App, profile: &str, work: &Path, project: &Path) -> Result<Nest> {
    let profiles = app.profiles()?;
    let Some(nest) = profiles.named(profile)?.nest(work, &app.paths) else {
        bail!(
            "{profile} is your usual Claude, and envai walls only a profile of its own. \
             Name one with --profile, or make one with envai add"
        )
    };
    Ok(nest.copy_of(project))
}

struct Asked<'a> {
    nest: &'a Nest,
    project: &'a Path,
    /// The project's settings files, where they are now.
    settings: &'a [PathBuf],
    start: &'a Path,
    args: &'a [OsString],
}

impl Asked<'_> {
    /// `so` is what came of it, for the person.
    fn refuse_open(&self, app: &App, so: &str) -> Result<()> {
        let config = app.record(self.nest)?.config.in_folder(self.start);
        let sealing = Sealing {
            project: self.project,
            start: outside::Start {
                nest: self.nest,
                config: &config,
                project: self.settings,
                args: self.args,
                managed: &managed_files(),
            },
            doors: &app.doors()?,
            paths: &app.paths,
        };
        let Unsealed { loose, by } = sealing.unsealed();
        if loose.is_empty() {
            return Ok(());
        }
        let name = app.name(self.nest)?;
        let mut fix = steps(&name, &config, Strictness::Whole);
        fix.extend(by.into_iter().map(|key| closing(&name, key)));
        bail!(
            "a sealed copy keeps your project out of Claude's reach, and for {name} here these \
             do not hold:\n\n{lines}\n\n{so}. {fix}",
            lines = listed(&loose),
            fix = run_or_take_out(&fix),
        )
    }
}

/// The command that has the setting `key` open the project no more.
fn closing(name: &str, key: Key) -> String {
    let to = match key {
        Key::Base => "none",
        _ => "<the other folders, or none>",
    };
    format!("envai config --profile {name} {} {to}", key.name())
}
