use anyhow::Result;
use serde_json::json;

use super::app::App;
use crate::core::account;
use crate::ui::report;

pub fn status(app: &App, json: bool) -> Result<()> {
    let nest = app.here()?;
    let record = app.record(&nest)?;
    let account = account::read(&nest, &record, &app.paths)?;
    if json {
        let status = json!({ "root": nest.root(), "record": record, "account": account });
        println!("{}", serde_json::to_string_pretty(&status)?);
    } else {
        println!("{}", report::status(&nest, &record, &account, app.home()));
    }
    Ok(())
}

pub fn list(app: &App, json: bool) -> Result<()> {
    let registry = app.store.load()?;
    if json {
        println!("{}", serde_json::to_string_pretty(&registry.nests)?);
    } else {
        println!("{}", report::list(&registry, app.home()));
    }
    Ok(())
}

/// The shell hook asks this on every `claude`, so it only reads the registry.
pub fn which(app: &App, quiet: bool) -> Result<()> {
    match app.here() {
        Ok(nest) if !quiet => println!("{}", nest.root().display()),
        Ok(_) => {}
        Err(_) if quiet => std::process::exit(1),
        Err(error) => return Err(error),
    }
    Ok(())
}
