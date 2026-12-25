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
use crate::core::confine::{Loose, of_project, outside};
use crate::core::fsutil::tilde;
use crate::core::nest::Nest;
use crate::core::scan::exposure::already_told;
use crate::core::scan::managed_files;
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
    /// What `of` says of what it starts beside itself in `cwd`.
    fn beside<T>(&self, cwd: &Path, of: impl Fn(&outside::Start) -> T) -> T {
        of(&outside::Start {
            nest: self.nest,
            config: self.config,
            project: &of_project(self.nest, cwd),
            args: self.args,
            managed: &managed_files(),
        })
    }

    fn walls(&self, cwd: &Path) -> Option<Walls<'_>> {
        let project = of_project(self.nest, cwd);
        Walls::around(self.nest, self.config, &project, self.args)
    }
}

/// Before a start inside walls: a line on what they do not hold, to a person
/// at the terminal, and again only when it has changed. Where there are no
/// walls nothing seems held, and nothing is said.
pub fn tell_outside(app: &App, cwd: &Path, started: &Started) {
    if !std::io::stderr().is_terminal() || !started.config.holds_commands() {
        return;
    }
    let line = walls::at_start(&started.beside(cwd, outside::rows));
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
    let walls = started.as_ref().and_then(|started| started.walls(cwd));
    let mut loose = guarantees::loose(walls.as_ref(), &app.doors()?);
    // With every guarantee held, one step down is enough.
    let less = match loose.is_empty() {
        true => Strictness::On,
        false => Strictness::Off,
    };
    if let Some(started) = started.as_ref().filter(|_| said.strict.is_whole()) {
        loose.extend(started.beside(cwd, outside::loose));
    }
    if loose.is_empty() {
        return Ok(Asked { strict: true });
    }
    bail!(
        "{what} is strict, and for {title} here these do not hold:\n\n{lines}\n\n\
         Nothing was started. {fix}\n\n\
         To ask for less:\n\n  envai config --profile {name} strict {less}",
        what = said.what,
        title = agent.agent().title(),
        lines = listed(&loose),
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
    Ok(run_or_take_out(&steps(&name, started.config, asked)))
}

/// Each on a line of its own, as a refusal lists them.
pub fn listed(loose: &[Loose]) -> String {
    let lines: Vec<String> = loose.iter().map(|one| format!("  {one}")).collect();
    lines.join("\n")
}

/// The commands that make the profile `name` hold what `asked` asks for, as
/// far as its settings decide it.
pub fn steps(name: &str, config: &NestConfig, asked: Strictness) -> Vec<String> {
    let mut steps = Vec::new();
    let mut set = |what: &str| steps.push(format!("envai config --profile {name} {what}"));
    if !config.confine {
        set("confine on");
    }
    if config.allow_net.is_none() {
        set("allow-net <sites>");
    }
    if asked.is_whole() {
        let takes_servers = config.allow_mcp.as_ref();
        if takes_servers.is_none_or(|names| !names.is_empty()) {
            set("allow-mcp none");
        }
        if !config.strict.is_whole() {
            set("strict whole");
        }
    }
    steps
}

/// With no command that would do, a person has to look themselves.
pub fn run_or_take_out(steps: &[String]) -> String {
    match steps.is_empty() {
        true => "Take out what is named above.".into(),
        false => format!("Run:\n\n  {}", steps.join("\n  ")),
    }
}

/// What is strict, as a person is told it, and the profile that says so.
struct Said {
    what: String,
    name: String,
    strict: Strictness,
}

/// The profile being started or the folder's own Claude profile, whichever
/// asks for more; the folder's where they ask the same.
fn strict_by(app: &App, cwd: &Path, started: Option<&Started>) -> Result<Option<Said>> {
    let of_started = started.map_or(Strictness::Off, |started| started.config.strict);
    let place = app.store.load()?.place(AgentKind::Claude, cwd, &app.paths);
    if let Some(nest) = place.and_then(|place| place.nest(&app.paths)) {
        let strict = app.record(&nest)?.config.strict;
        if strict.is_on() && strict >= of_started {
            return Ok(Some(Said {
                what: tilde(cwd, app.home()),
                name: app.name(&nest)?,
                strict,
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
