//! A strict folder starts an agent only where every guarantee envai makes
//! holds, and a wholly strict one where nothing runs outside the walls
//! either: checked before each start, on every path a start takes.

use std::ffi::OsString;
use std::io::IsTerminal;
use std::path::Path;

use anyhow::{Result, bail};

use super::app::App;
use crate::core::agent::AgentKind;
use crate::core::config::NestConfig;
use crate::core::confine::guarantees::{self, Walls};
use crate::core::confine::outside;
use crate::core::fsutil::tilde;
use crate::core::nest::Nest;
use crate::core::scan::exposure::already_told;
use crate::core::scan::managed_settings;
use crate::core::strictness::Strictness;
use crate::ui::walls;

/// What the line on the walls is remembered by.
const WALLS: &str = "Claude's walls";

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

impl Started<'_> {
    /// What it starts beside itself.
    fn beside(&self, cwd: &Path) -> [outside::Row; 4] {
        outside::rows(&outside::Start {
            nest: self.nest,
            config: self.config,
            cwd,
            args: self.args,
            managed: &managed_settings(),
        })
    }
}

/// Before a start inside walls: a line on what they do not hold, to a person
/// at the terminal, and again only when it has changed. Where there are no
/// walls nothing seems held, and nothing is said.
pub fn tell_outside(app: &App, cwd: &Path, started: &Started) {
    if !std::io::stderr().is_terminal() || !started.config.holds_commands() {
        return;
    }
    let line = walls::at_start(&started.beside(cwd));
    let config_dir = &app.paths.config_dir;
    if !already_told(config_dir, WALLS, &started.nest.profile(), cwd, &line) {
        eprintln!("{line}");
    }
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
    let mut lines: Vec<String> = unheld
        .iter()
        .map(|row| format!("  {}: {}", row.guarantee.name(), row.why))
        .collect();
    // With every guarantee held, one step down is enough.
    let less = match lines.is_empty() {
        true => Strictness::On,
        false => Strictness::Off,
    };
    if let Some(started) = started.as_ref().filter(|_| said.strict.is_whole()) {
        let loose = started.beside(cwd).into_iter().filter(|row| !row.is_held());
        lines.extend(loose.map(|row| format!("  {}: {}", row.process.name(), row.why)));
    }
    if lines.is_empty() {
        return Ok(Asked { strict: true });
    }
    bail!(
        "{what} is strict, and for {title} here these do not hold:\n\n{lines}\n\n\
         Nothing was started. {fix}\n\n\
         To ask for less:\n\n  envai config --profile {name} strict {less}",
        what = said.what,
        title = agent.agent().title(),
        lines = lines.join("\n"),
        fix = fix(app, agent, started.as_ref(), said.strict)?,
        name = said.name,
    )
}

/// Whether a start here with the settings `config` is strict; it is taken to
/// be where that cannot be told.
pub fn is_here(app: &App, config: Option<&NestConfig>) -> bool {
    let of_folder = || !matches!(strict_by(app, &app.cwd, None), Ok(None));
    config.is_some_and(|config| config.strict.is_on()) || of_folder()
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
fn fix(
    app: &App,
    agent: AgentKind,
    started: Option<&Started>,
    asked: Strictness,
) -> Result<String> {
    if agent != AgentKind::Claude {
        return Ok(
            "envai cannot wall this agent yet; start it in a folder that is not strict.".into(),
        );
    }
    let Some(started) = started else {
        return Ok(
            "envai walls only a profile of its own; start the folder's, with envai run.".into(),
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
    if asked.is_whole() {
        let takes_servers = started.config.allow_mcp.as_ref();
        if takes_servers.is_none_or(|names| !names.is_empty()) {
            steps.push(format!("envai config --profile {name} allow-mcp none"));
        }
        if !started.config.strict.is_whole() {
            steps.push(format!("envai config --profile {name} strict whole"));
        }
    }
    Ok(match steps.is_empty() {
        true => "Take out what is named above.".into(),
        false => format!("Run:\n\n  {}", steps.join("\n  ")),
    })
}

/// What is strict, as a person is told it, and the profile that says so.
struct Said {
    what: String,
    name: String,
    /// What of the folder and of the profile started asks for more.
    strict: Strictness,
}

/// The profile being started, or else the folder's own Claude profile.
fn strict_by(app: &App, cwd: &Path, started: Option<&Started>) -> Result<Option<Said>> {
    let of_started = started.map_or(Strictness::Off, |started| started.config.strict);
    let place = app.store.load()?.place(AgentKind::Claude, cwd, &app.paths);
    if let Some(nest) = place.and_then(|place| place.nest(&app.paths)) {
        let of_folder = app.record(&nest)?.config.strict;
        if of_folder.is_on() {
            return Ok(Some(Said {
                what: tilde(cwd, app.home()),
                name: app.name(&nest)?,
                strict: of_folder.max(of_started),
            }));
        }
    }
    let Some(started) = started.filter(|_| of_started.is_on()) else {
        return Ok(None);
    };
    let name = app.name(started.nest)?;
    Ok(Some(Said {
        what: format!("the profile {name}"),
        name,
        strict: of_started,
    }))
}
