//! codeglance for a profile: on puts its MCP server into the profile through
//! the agent's own command (and, for Claude, its hook into the settings), off
//! takes both out. Installing it is cargo's, at the terminal.

use std::cell::OnceCell;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};

use super::app::App;
use super::codeglance_approval as approval;
use super::config;
use super::outside;
use super::run;
use super::skills;
use crate::core::agent::AgentKind;
use crate::core::codeglance::hooks::{self, CLAUDE, HookFile, SETTINGS};
use crate::core::codeglance::instructions::{self, Done, State};
use crate::core::codeglance::{self, NAME, codex_trust};
use crate::core::config::Key;
use crate::core::fsutil::{read_or_empty, refuse_dangling, rewrite, tilde};
use crate::core::launch;
use crate::core::named;
use crate::core::profile::{Kind, Profile};

/// Codex runs a hook only once the person trusted it.
const CODEX_TRUST: &str = ". Codex runs its hook once you trust it: /hooks in Codex";
const NO_CLAUDE: &str = "this profile has no Claude of its own yet: start it once, then try again";

/// `envai codeglance [on|off] [profile]`.
pub fn run(app: &App, state: Option<&str>, name: Option<&str>) -> Result<()> {
    let Some(state) = state else {
        println!("{}", listed(app)?);
        return Ok(());
    };
    let home = match name {
        Some(name) => app.profiles()?.named(name)?.home.clone(),
        None => match app.place()? {
            Some(place) => place.profile,
            None => bail!("nothing starts here: name the profile"),
        },
    };
    println!("{}", switch(app, &home, state == "on")?);
    Ok(())
}

/// Whether it is installed, and which profiles have it.
fn listed(app: &App) -> Result<String> {
    let mut lines = vec![match program(app) {
        Some(program) => format!("codeglance {}", program.display()),
        None => not_installed(),
    }];
    // Asked once, and only if a profile has codeglance to judge it against.
    let given = OnceCell::new();
    let today =
        || given.get_or_init(|| program(app).and_then(|program| codeglance::skill(&program)));
    // The names of its tools are asked once too, for an agent that needs them.
    let named = OnceCell::new();
    let tools = || {
        named.get_or_init(|| {
            program(app).and_then(|program| {
                codeglance::approval::listed_tools(&program, &app.paths.cache_dir)
            })
        })
    };
    for profile in &app.profiles()?.list {
        let on = is_on(profile, app.home());
        let stale = is_stale(profile) || on && !approved_tools(profile, || tools().as_deref());
        let state = match (on, stale) {
            (true, true) => format!(
                "on, written by an older envai: envai codeglance on {}",
                profile.name
            ),
            (true, false) if waits(profile) => format!("on; {}", codex_trust::ASK),
            (true, false) => "on".into(),
            (false, _) => "off".into(),
        };
        let told = match on {
            true => {
                instructions_state(app, profile) + &skills::listed(app, profile, today().as_deref())
            }
            false => String::new(),
        };
        lines.push(format!("  {}  {state}{told}", profile.name));
    }
    Ok(lines.join("\n"))
}

/// A Claude profile whose hook an older envai wrote: subagents are not told
/// apart on the board until it is written again.
/// A Codex profile whose codeglance entries were never trusted in Codex.
pub fn waits(profile: &Profile) -> bool {
    profile.agent == AgentKind::Codex && codex_trust::waiting(&profile.home)
}

/// Whether the profile's file lets codeglance's tools run without asking.
fn approved_tools<'a>(profile: &Profile, tools: impl FnOnce() -> Option<&'a [String]>) -> bool {
    codeglance::approval::is_current(profile, tools)
}

fn is_stale(profile: &Profile) -> bool {
    if profile.agent != AgentKind::Claude {
        return false;
    }
    let settings = fs::read_to_string(profile.home.join(SETTINGS)).unwrap_or_default();
    hooks::has(&settings) && !hooks::is_whole(&settings)
}

/// The program, where it is installed.
pub fn program(app: &App) -> Option<PathBuf> {
    codeglance::program(std::env::var_os("PATH"), app.home())
}

/// Whether the profile's agent starts codeglance.
pub fn is_on(profile: &Profile, home: &Path) -> bool {
    profile
        .agent
        .agent()
        .lists_server(&profile.home, home, NAME)
}

/// Before a Claude starts from `profile`: its hook as this envai writes it,
/// where an older envai wrote another. One read; written only on a change.
pub fn keep_hook_current(app: &App, profile: &Path) -> Result<()> {
    let Some(program) = program(app) else {
        return Ok(());
    };
    let program = program.to_string_lossy();
    rewrite(&profile.join(SETTINGS), |before| {
        CLAUDE.current(before, &program)
    })?;
    Ok(())
}

/// Before an agent starts from `profile`: its codeglance tools approved.
pub fn keep_approval_current(app: &App, profile: &Path) -> Result<()> {
    approval::keep_current(app, profile)
}

/// codeglance on or off for the profile at `home`, from its next start.
pub fn switch(app: &App, home: &Path, on: bool) -> Result<String> {
    let profiles = app.profiles()?;
    let profile = profiles.at(home).context("that profile is gone")?;
    let agent = profile.agent.agent();
    if !on {
        let allowed = allow_server(app, profile, false)?;
        let asking = approval::switch(app, profile, None, false);
        if is_on(profile, app.home()) {
            ask(app, profile, &agent.remove_server(NAME))?;
        }
        set_hook(profile, None)?;
        let left = match still_read_with_codeglance(app, &profiles.list, profile, instructions_of) {
            true => String::new(),
            false => set_instructions(app, profile, false),
        };
        let skills = match still_read_with_codeglance(app, &profiles.list, profile, skills::root) {
            true => String::new(),
            false => skills::take_out(app, profile),
        };
        return Ok(format!(
            "codeglance is off for {}{allowed}{asking}{left}{skills}",
            profile.name
        ));
    }
    let program = program(app).with_context(not_installed)?;
    // Both writes are checked before either is made: a hook file envai
    // cannot write leaves no server behind it.
    hook_writable(profile, &program)?;
    let serve = codeglance::serve(&program);
    match agent.server_command(&profile.home, app.home(), NAME) {
        Some(command) if command == serve[0] => {}
        // One that starts another program, as one moved from cargo to
        // Homebrew, is taken out first: the agent adds no name twice.
        Some(_) => {
            ask(app, profile, &agent.remove_server(NAME))?;
            ask(app, profile, &agent.add_server(NAME, &serve))?;
        }
        None => ask(app, profile, &agent.add_server(NAME, &serve))?,
    }
    set_hook(profile, Some(&program))?;
    let allowed =
        allow_server(app, profile, true)? + &approval::switch(app, profile, Some(&program), true);
    let left = set_instructions(app, profile, true) + &skills::put(app, profile, &program);
    let trust = match profile.agent {
        AgentKind::Codex => CODEX_TRUST,
        _ => "",
    };
    Ok(format!(
        "codeglance is on for {}: from its next start{allowed}{trust}{left}",
        profile.name
    ))
}

/// Installs it with cargo, at the terminal.
pub fn install(app: &App) -> Result<String> {
    codeglance::install(std::env::var_os("PATH"), app.home())?;
    Ok("codeglance is installed. Press a on a profile to give it to its agent".into())
}

/// What is said where it is not installed, with how this Mac installs it.
fn not_installed() -> String {
    format!(
        "codeglance is not installed. Install it with: {} (or press a on a profile in the \
         dashboard)",
        codeglance::getting(std::env::var_os("PATH")).line()
    )
}

/// The newest in place of the one there, the way that one was installed.
pub fn upgrade(app: &App) -> Result<String> {
    let path = std::env::var_os("PATH");
    codeglance::upgrading(program(app).as_deref(), path.clone()).run(path, app.home())?;
    let version = program(app).and_then(|program| codeglance::version(&program));
    let said = match version {
        Some(version) => format!("codeglance {version} is installed"),
        None => "codeglance is installed".into(),
    };
    Ok(said + &renew_skills(app) + &approval::renew_all(app))
}

/// codeglance's skill again, from the program just installed, in every
/// profile that has codeglance. What goes wrong is said, nothing is fatal.
fn renew_skills(app: &App) -> String {
    let Some(text) = program(app).and_then(|program| codeglance::skill(&program)) else {
        return String::new();
    };
    match app.profiles() {
        Ok(profiles) => {
            let roots = profiles
                .list
                .iter()
                .filter(|profile| is_on(profile, app.home()))
                .map(|profile| skills::root(app, profile));
            skills::renew(app.home(), roots, &text)
        }
        Err(error) => format!(". codeglance's skill was not renewed: {error:#}"),
    }
}

/// The agent of the profile told `args`, its answer kept off the screen.
fn ask(app: &App, profile: &Profile, args: &[String]) -> Result<()> {
    let mut command = agent_command(app, profile, args)?;
    let said = command
        .stdin(Stdio::null())
        .output()
        .with_context(|| format!("cannot start {}", profile.agent.agent().command()))?;
    if !said.status.success() {
        let why = String::from_utf8_lossy(&said.stderr);
        bail!("{} said: {}", profile.agent.agent().title(), why.trim())
    }
    Ok(())
}

/// The profile's own agent, the way envai starts it, with `args`. Asked
/// from the home folder, as a login is: no folder's settings are read.
fn agent_command(app: &App, profile: &Profile, args: &[String]) -> Result<Command> {
    if profile.starts_own_command() {
        outside::ready(profile.agent, app.home())?;
    }
    if let Some(outside) = profile.agent.outside() {
        let mut command = outside.at_work(&profile.home, app.home(), app.home());
        command.args(args);
        return Ok(command);
    }
    if profile.kind == Kind::Usual {
        let mut claude = run::usual(app.home());
        claude.args(args);
        return Ok(claude);
    }
    let nest = app.nest_in(profile, app.home()).context(NO_CLAUDE)?;
    let args: Vec<OsString> = args.iter().map(OsString::from).collect();
    let record = app.record(&nest)?;
    let ready = launch::prepare(
        &nest,
        &record,
        &app.paths,
        nest.root(),
        &args,
        std::env::vars_os(),
    )?;
    Ok(ready.command)
}

/// codeglance's hook in the hook file of the profile's agent, run as
/// `program`, or taken out with none. Written where a linked file points.
fn set_hook(profile: &Profile, program: Option<&Path>) -> Result<()> {
    let Some(file) = HookFile::of(profile.agent) else {
        return Ok(());
    };
    rewrite(&profile.home.join(file.name), |before| match program {
        Some(program) => file.with(before, &program.to_string_lossy()),
        None if hooks::has(before) => hooks::without(before),
        None => Ok(before.to_owned()),
    })?;
    Ok(())
}

/// Whether codeglance's hook could be written into the profile's hook file
/// as it is now: one envai cannot read, or a link to nothing, is an error.
fn hook_writable(profile: &Profile, program: &Path) -> Result<()> {
    let Some(file) = HookFile::of(profile.agent) else {
        return Ok(());
    };
    let path = profile.home.join(file.name);
    refuse_dangling(&path)?;
    file.with(&read_or_empty(&path)?, &program.to_string_lossy())
        .with_context(|| format!("{} was left as it is, and so was the agent", path.display()))?;
    Ok(())
}

/// The agent's global instructions file of the profile.
fn instructions_of(app: &App, profile: &Profile) -> PathBuf {
    instructions::file_of(profile.agent, &profile.home, app.home())
}

/// Whether another profile's agent reads the same file as this one's `path`
/// (a link to one file, or one for every profile of the agent) and still has
/// codeglance: what envai put there stays for it. Asked after this profile's
/// server is gone, so an agent whose servers are shared too is off for all
/// of them.
fn still_read_with_codeglance(
    app: &App,
    profiles: &[Profile],
    profile: &Profile,
    path: impl Fn(&App, &Profile) -> PathBuf,
) -> bool {
    let file = same_file(&path(app, profile));
    profiles.iter().any(|other| {
        other.home != profile.home
            && same_file(&path(app, other)) == file
            && is_on(other, app.home())
    })
}

/// The file a path names, through links; the path itself where none is there.
fn same_file(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_owned())
}

/// envai's lines in the agent's global instructions, or taken out, last:
/// what was left undone is said after the rest, and stops nothing.
fn set_instructions(app: &App, profile: &Profile, on: bool) -> String {
    let file = instructions_of(app, profile);
    let done = match on {
        true => instructions::write(&file),
        false => instructions::remove(&file),
    };
    let shown = tilde(&file, app.home());
    match done {
        Done::Done => String::new(),
        Done::Unpaired => format!(
            ". {shown} has envai's marker lines unpaired (one without the other, or more \
             than one), so it was left as it is"
        ),
        Done::Dangling => {
            format!(". {shown} links to a file that is not there, so it was left as it is")
        }
        Done::Failed(why) => format!(". {shown} was left as it is: {why}"),
    }
}

/// What the list says of envai's lines in a profile that has codeglance.
fn instructions_state(app: &App, profile: &Profile) -> String {
    match instructions::state(&instructions_of(app, profile)) {
        State::Written => String::new(),
        State::Missing => format!(
            "; instructions missing: envai codeglance on {}",
            profile.name
        ),
        State::Unpaired => "; instructions: unpaired markers, left alone".into(),
        State::Unreadable => "; instructions unreadable, left alone".into(),
    }
}

/// A confined Claude takes only the servers it names: codeglance joins the
/// list when it is on, and leaves it when it is off.
fn allow_server(app: &App, profile: &Profile, on: bool) -> Result<String> {
    let Some(nest) = profile
        .agent
        .is_claude()
        .then(|| app.nest_in(profile, app.home()))
        .flatten()
    else {
        return Ok(String::new());
    };
    let Some(mut names) = app.record(&nest)?.config.allow_mcp else {
        return Ok(String::new());
    };
    let has = names.iter().any(|name| name == NAME);
    match (on, has) {
        (true, false) => names.push(NAME.into()),
        (false, true) => names.retain(|name| name != NAME),
        _ => return Ok(String::new()),
    }
    config::set(app, &nest, Key::AllowMcp, &named::show(&Some(names)))?;
    Ok(match on {
        true => ", and the MCP servers it may take name it".into(),
        false => ", and the MCP servers it may take no longer name it".into(),
    })
}
