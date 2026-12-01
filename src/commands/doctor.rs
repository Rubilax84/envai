use anyhow::{Result, bail};

use super::app::App;
use crate::core::claude::SANDBOX_VAR;
use crate::core::doctor::{Examined, Verdict, examine};
use crate::core::nest::Nest;
use crate::ui::report;

pub fn run(app: &App, nest: &Nest) -> Result<()> {
    let record = app.record(nest)?;
    let findings = examine(&Examined {
        nest,
        record: &record,
        paths: &app.paths,
        terminal: app.terminal(),
        sandboxed: std::env::var_os(SANDBOX_VAR).is_some(),
    });
    println!("{}", report::heading(&app.name(nest)?, nest, app.home()));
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
