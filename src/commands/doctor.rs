use std::fs;
use std::path::Path;

use anyhow::{Result, bail};

use super::app::App;
use super::codeglance;
use super::show;
use crate::core::agent::AgentKind;
use crate::core::claude::SANDBOX_VAR;
use crate::core::codeglance::checkup::{self, Glanced};
use crate::core::codeglance::hooks::SETTINGS;
use crate::core::codeglance::{MODEL_VAR, NAME, copies, getting, model};
use crate::core::doctor::{Examined, Finding, Verdict, examine};
use crate::core::gh_account::{WAIT, ask, default_dir, finding};
use crate::core::gh_wrapper::Wrapper;
use crate::core::nest::Nest;
use crate::core::profile::{Kind, Profile};
use crate::ui::report;

/// `envai doctor [profile]`: the whole profile, or for the usual Claude,
/// which envai leaves as it is, only what envai keeps there: codeglance.
pub fn run(app: &App, name: Option<&str>) -> Result<()> {
    let refused = match app.target(name) {
        Ok(nest) => return whole(app, &nest),
        Err(refused) => refused,
    };
    match usual_meant(app, name)? {
        Some(profile) => usual(app, &profile),
        None => Err(refused),
    }
}

/// The usual Claude, where it is the profile named, or the one Claude starts
/// here, decided as `envai current` decides it: by this folder, this
/// terminal, else the person's default.
fn usual_meant(app: &App, name: Option<&str>) -> Result<Option<Profile>> {
    let profiles = app.profiles()?;
    let meant = match name {
        Some(name) => Some(profiles.named(name)?),
        None => profiles.at(&show::starts(app, &profiles, AgentKind::Claude)?.profile),
    };
    Ok(meant
        .filter(|profile| profile.kind == Kind::Usual && profile.agent == AgentKind::Claude)
        .cloned())
}

fn usual(app: &App, profile: &Profile) -> Result<()> {
    let mut findings = code_map(app, &profile.home, &profile.name);
    findings.push(gh_account(app, None));
    println!("{}", report::usual_heading(&profile.name));
    println!("{}", report::findings(&findings));
    verdict(&findings)
}

/// Every check of a profile envai starts.
pub fn whole(app: &App, nest: &Nest) -> Result<()> {
    let record = app.record(nest)?;
    let name = app.name(nest)?;
    let mut findings = examine(&Examined {
        nest,
        record: &record,
        paths: &app.paths,
        terminal: app.terminal(),
        sandboxed: std::env::var_os(SANDBOX_VAR).is_some(),
        path: std::env::var_os("PATH"),
    });
    findings.extend(code_map(app, &nest.profile(), &name));
    findings.push(gh_account(app, record.config.gh_config.as_deref()));
    println!("{}", report::heading(&name, nest, app.home()));
    println!("{}", report::findings(&findings));
    verdict(&findings)
}

/// Fails with the number of broken checks.
fn verdict(findings: &[Finding]) -> Result<()> {
    match findings
        .iter()
        .filter(|finding| finding.verdict == Verdict::Broken)
        .count()
    {
        0 => Ok(()),
        1 => bail!("1 check failed"),
        failed => bail!("{failed} checks failed"),
    }
}

/// The GitHub account gh uses in the profile's folders: the folder it
/// names, or gh's own. The real gh is asked, never the wrapper, which would
/// pick by the folder doctor is run in.
fn gh_account(app: &App, named: Option<&Path>) -> Finding {
    let home = app.home();
    let dir = named.map_or_else(
        || default_dir(home, std::env::var_os("XDG_CONFIG_HOME")),
        Path::to_path_buf,
    );
    let gh = Wrapper::in_home(home).real_gh(std::env::var_os("PATH").as_deref());
    let account = ask(gh.as_deref(), &dir, WAIT);
    finding(&account, &dir, named.is_none(), home)
}

/// codeglance, where the profile's Claude has it.
fn code_map(app: &App, profile: &Path, name: &str) -> Vec<Finding> {
    let settings = fs::read_to_string(profile.join(SETTINGS)).unwrap_or_default();
    let program = codeglance::program(app);
    let copies = copies(std::env::var_os("PATH"), app.home());
    let claude = AgentKind::Claude.agent();
    checkup::examine(&Glanced {
        name,
        settings: &settings,
        listed: claude.lists_server(profile, app.home(), NAME),
        program: program.as_deref(),
        copies: &copies,
        getting: getting(std::env::var_os("PATH")),
        model: model(std::env::var_os(MODEL_VAR), app.home()),
        home: app.home(),
    })
}
