//! What `envai scan` shows and never changes: the files a person trusted,
//! and what a judge would be sent of a file. Neither needs a terminal:
//! both only read.

use std::path::Path;
use std::time::SystemTime;

use anyhow::{Context, Result};

use super::super::app::App;
use super::judging::{Starting, refused};
use super::{agent_of, profile_of, untrusted};
use crate::core::agent::AgentKind;
use crate::core::scan::opinion;
use crate::core::scan::{Trusted, escaped};
use crate::ui::scan as said;

/// `envai scan --trusted`: every trusted file, when it was trusted, and
/// whether its bytes are still those trusted.
pub fn list_trusted(app: &App) -> Result<()> {
    let listed = Trusted::listed(&app.paths.config_dir);
    let each: Vec<_> = listed.into_iter().map(|it| (it.now(), it)).collect();
    let now = SystemTime::now();
    println!("{}", said::trusted_list(&each, app.home(), now));
    Ok(())
}

/// `envai scan --judge-preview <file>`: what a judge would be sent of
/// `file`, where the agent reads it here as instructions; no judge asked.
pub fn judge_preview(
    app: &App,
    agent: Option<AgentKind>,
    name: Option<&str>,
    file: &Path,
) -> Result<()> {
    let agent = agent_of(app, agent, name)?;
    let profile = profile_of(app, agent, name)?;
    let given = app.cwd.join(file);
    let real = given
        .canonicalize()
        .with_context(|| format!("cannot find {}", escaped(&given.to_string_lossy())))?;
    let starting = Starting {
        agent,
        profile: &profile,
        cwd: &app.cwd,
        args: &[],
    };
    let report = untrusted(app, &starting);
    let title = agent.agent().title();
    // The scan keeps each file by its real path, as `real` is.
    if !report.read.contains(&real) {
        println!("{}", said::not_sent(&real, title, app.home()));
        return Ok(());
    }
    let config_dir = &app.paths.config_dir;
    let shown = opinion::preview(&real, &Trusted::load(config_dir), config_dir);
    println!("{}", said::preview(&real, &shown, app.home()));
    if let Some(why) = refused(app, &starting, &report) {
        println!("{}", said::kept_back(title, &why));
    }
    Ok(())
}
