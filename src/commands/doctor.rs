use std::fs;

use anyhow::{Result, bail};

use super::app::App;
use super::codeglance;
use crate::core::agent::AgentKind;
use crate::core::claude::SANDBOX_VAR;
use crate::core::codeglance::checkup::{self, Glanced};
use crate::core::codeglance::hooks::SETTINGS;
use crate::core::codeglance::{MODEL_VAR, NAME, model};
use crate::core::doctor::{Examined, Finding, Verdict, examine};
use crate::core::nest::Nest;
use crate::ui::report;

pub fn run(app: &App, nest: &Nest) -> Result<()> {
    let record = app.record(nest)?;
    let name = app.name(nest)?;
    let mut findings = examine(&Examined {
        nest,
        record: &record,
        paths: &app.paths,
        terminal: app.terminal(),
        sandboxed: std::env::var_os(SANDBOX_VAR).is_some(),
    });
    findings.extend(code_map(app, nest, &name));
    println!("{}", report::heading(&name, nest, app.home()));
    println!("{}", report::findings(&findings));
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

/// codeglance, where the profile's Claude has it.
fn code_map(app: &App, nest: &Nest, name: &str) -> Vec<Finding> {
    let profile = nest.profile();
    let settings = fs::read_to_string(profile.join(SETTINGS)).unwrap_or_default();
    let program = codeglance::program(app);
    let claude = AgentKind::Claude.agent();
    checkup::examine(&Glanced {
        name,
        settings: &settings,
        listed: claude.lists_server(&profile, app.home(), NAME),
        program: program.as_deref(),
        model: model(std::env::var_os(MODEL_VAR), app.home()),
        home: app.home(),
    })
}
