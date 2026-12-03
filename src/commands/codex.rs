//! What envai does with a Codex profile: starts it, signs it in and out and
//! says how it is signed in. Codex keeps everything else as it is.

use std::ffi::OsString;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use serde_json::json;

use super::app::App;
use crate::core::agent::{AgentKind, Home};
use crate::core::codex::{self, ASK, Codex};
use crate::core::profile::{Kind, Profile};
use crate::ui::{report, theme};

const AGENT: AgentKind = AgentKind::Codex;

/// Becomes the Codex of the named profile, or of the folder: signals, the
/// terminal and the exit code are its own.
pub fn exec(app: &App, name: Option<&str>, args: &[OsString]) -> Result<()> {
    let profile = match name {
        Some(name) => Some(named(app, name)?.home),
        None => app.place_of(AGENT)?.map(|place| place.profile),
    };
    let profile = match profile.or_else(|| app.named_by(AGENT)) {
        Some(profile) => profile,
        None => return app.nothing_here(),
    };
    let mut codex = codex::command(moved(app, &profile), &app.cwd);
    Err(codex.args(args).exec()).context("cannot start Codex")
}

/// A session in `folder`, from which one comes back.
pub fn open(app: &App, profile: &Path, folder: &Path) -> Result<()> {
    let opened = codex::command(moved(app, profile), folder).status();
    opened.context("cannot start Codex")?;
    Ok(())
}

/// The named profile, which must be Codex's.
fn named(app: &App, name: &str) -> Result<Profile> {
    let profile = app.profiles()?.named(name)?.clone();
    if profile.agent != AGENT {
        bail!(
            "{name} is a {} profile, not a Codex one",
            profile.agent.agent().title()
        )
    }
    Ok(profile)
}

/// The usual profile is Codex as it is without envai.
fn moved<'a>(app: &App, profile: &'a Path) -> Option<&'a Path> {
    (profile != Codex.usual_profile(app.home())).then_some(profile)
}

/// Asked from the home folder, where no project's settings are read.
fn codex_of(app: &App, profile: &Path) -> Command {
    codex::command(moved(app, profile), app.home())
}

/// The usual profile is signed in and out by Codex itself, as without envai.
fn refuse_usual(profile: &Profile) -> Result<()> {
    if profile.kind == Kind::Usual {
        bail!("this is your usual Codex. envai leaves it as it is: use codex itself")
    }
    Ok(())
}

pub fn login(app: &App, profile: &Profile) -> Result<()> {
    refuse_usual(profile)?;
    let signed_in = codex_of(app, &profile.home).arg("login").status();
    if !signed_in.context("cannot start Codex")?.success() {
        bail!(
            "Codex did not sign in. Try again with envai login {}",
            profile.name
        )
    }
    let how = how_signed_in(app, &profile.home)?;
    let with = how.map_or(String::new(), |how| format!(" with {how}"));
    println!("{} {}{with}", theme::good("✓ Signed in to"), profile.name);
    Ok(())
}

pub fn logout(app: &App, profile: &Profile) -> Result<()> {
    refuse_usual(profile)?;
    sign_out(app, &profile.home)
}

pub fn sign_out(app: &App, profile: &Path) -> Result<()> {
    let signed_out = codex_of(app, profile).arg("logout").status();
    if !signed_out.context("cannot start Codex")?.success() {
        bail!("Codex did not sign out")
    }
    Ok(())
}

/// What Codex says of its login, never the login itself.
fn how_signed_in(app: &App, profile: &Path) -> Result<Option<String>> {
    let said = codex_of(app, profile).args(ASK).output();
    let said = said.context("cannot start Codex")?;
    let text = [said.stdout, said.stderr].concat();
    Ok(codex::said_login(&String::from_utf8_lossy(&text)))
}

pub fn status(app: &App, profile: &Profile, json: bool) -> Result<()> {
    let how = how_signed_in(app, &profile.home)?;
    let folders: Vec<&Path> = profile.folders.keys().map(PathBuf::as_path).collect();
    if json {
        let status = json!({
            "agent": profile.agent, "profile": profile.home, "login": how, "folders": folders,
        });
        println!("{}", serde_json::to_string_pretty(&status)?);
        return Ok(());
    }
    let title = Codex.title();
    let home = app.home();
    let page = report::plain_status(
        &profile.name,
        title,
        &profile.home,
        how.as_deref(),
        &folders,
        home,
    );
    println!("{page}");
    Ok(())
}

/// A profile envai made, ready to sign in.
pub fn add(app: &App, name: &str, home: PathBuf, no_login: bool) -> Result<()> {
    let profile = Profile {
        agent: AGENT,
        name: name.into(),
        kind: Kind::Made,
        home,
        identity: Default::default(),
        record: None,
        folders: Default::default(),
        is_default: false,
    };
    if !no_login && std::io::IsTerminal::is_terminal(&std::io::stdin()) {
        login(app, &profile)?;
    }
    app.make_typing_work();
    println!(
        "Go to a folder and run {}",
        theme::accent(format!("envai use {name}"))
    );
    Ok(())
}
