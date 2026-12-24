//! A strict folder starts an agent only where every guarantee envai makes
//! holds: checked before each start, on every path a start takes.

use std::ffi::OsString;
use std::path::Path;

use anyhow::{Result, bail};

use super::app::App;
use crate::core::agent::AgentKind;
use crate::core::config::NestConfig;
use crate::core::confine::guarantees::{self, Walls};
use crate::core::fsutil::tilde;
use crate::core::nest::Nest;

/// That strictness was asked before a start, and the answer. The scan, which
/// every start goes through, takes one, so no start can leave the question out.
pub struct Asked {
    strict: bool,
}

impl Asked {
    /// Signing in and out starts no session: no model reads or runs anything,
    /// so a strict folder does not keep a person from it.
    pub fn of_signing() -> Self {
        Self { strict: false }
    }

    pub fn is_strict(&self) -> bool {
        self.strict
    }
}

/// The profile of Claude's being started, whose walls envai puts up.
pub struct Started<'a> {
    pub nest: &'a Nest,
    /// Its settings for the folder it starts in.
    pub config: &'a NestConfig,
    pub args: &'a [OsString],
}

/// A strict folder, or a strict profile being started, lets `agent` start in
/// `cwd` only where every guarantee holds.
pub fn refuse_unheld(
    app: &App,
    agent: AgentKind,
    cwd: &Path,
    started: Option<Started>,
) -> Result<Asked> {
    let Some(said) = strict_by(app, cwd, started.as_ref())? else {
        return Ok(Asked { strict: false });
    };
    let walls = started
        .as_ref()
        .and_then(|s| Walls::around(s.nest, s.config, cwd, s.args));
    let rows = guarantees::rows(walls.as_ref(), &app.doors()?);
    let unheld = guarantees::unheld(&rows);
    if unheld.is_empty() {
        return Ok(Asked { strict: true });
    }
    let lines: Vec<String> = unheld
        .iter()
        .map(|row| format!("  {}: {}", row.guarantee.name(), row.why))
        .collect();
    bail!(
        "{what} is strict, and for {title} here these do not hold:\n{lines}\n\
         Nothing was started. {fix}To turn strict off: envai config --profile {name} strict off",
        what = said.what,
        title = agent.agent().title(),
        lines = lines.join("\n"),
        fix = fix(app, agent, started.as_ref())?,
        name = said.name,
    )
}

/// Whether a start here with the settings `config` is strict; it is taken to
/// be where that cannot be told.
pub fn is_here(app: &App, config: Option<&NestConfig>) -> bool {
    let of_folder = || !matches!(strict_by(app, &app.cwd, None), Ok(None));
    config.is_some_and(|config| config.strict) || of_folder()
}

/// Where the folder is strict, only its own Claude may start in a copy of it:
/// the copy lies outside the folder, where its strictness is not asked.
pub fn refuse_stranger(app: &App, agent: AgentKind, profile: &Path) -> Result<()> {
    let Some(said) = strict_by(app, &app.cwd, None)? else {
        return Ok(());
    };
    let own = app.profiles()?.named(&said.name)?.home == profile;
    if agent == AgentKind::Claude && own {
        return Ok(());
    }
    bail!(
        "{what} is strict: in a copy of it only the Claude of {name} starts",
        what = said.what,
        name = said.name
    )
}

/// What can be done besides turning strict off.
fn fix(app: &App, agent: AgentKind, started: Option<&Started>) -> Result<String> {
    if agent != AgentKind::Claude {
        return Ok(
            "envai cannot wall this agent yet; start it in a folder that is not strict. ".into(),
        );
    }
    let Some(started) = started else {
        return Ok(
            "envai walls only a profile of its own; start the folder's, with envai run. ".into(),
        );
    };
    let name = app.name(started.nest)?;
    let mut steps = Vec::new();
    if !started.config.confine {
        steps.push(format!("envai config --profile {name} confine on"));
    }
    if started.config.allow_net.is_none() {
        steps.push(format!("envai config --profile {name} allow-net <sites>"));
    }
    Ok(match steps.is_empty() {
        true => "Take out what is named above. ".into(),
        false => format!("Run {}. ", steps.join(" and ")),
    })
}

/// What is strict, as a person is told it, and the profile that says so.
struct Said {
    what: String,
    name: String,
}

/// The profile being started, or else the folder's own Claude profile.
fn strict_by(app: &App, cwd: &Path, started: Option<&Started>) -> Result<Option<Said>> {
    let place = app.store.load()?.place(AgentKind::Claude, cwd, &app.paths);
    if let Some(nest) = place.and_then(|place| place.nest(&app.paths))
        && app.record(&nest)?.config.strict
    {
        return Ok(Some(Said {
            what: tilde(cwd, app.home()),
            name: app.name(&nest)?,
        }));
    }
    let Some(started) = started.filter(|started| started.config.strict) else {
        return Ok(None);
    };
    let name = app.name(started.nest)?;
    Ok(Some(Said {
        what: format!("the profile {name}"),
        name,
    }))
}
