use anyhow::Result;

use super::app::App;
use crate::core::base;
use crate::core::config::{Key, NestConfig};
use crate::core::isolation;
use crate::core::nest::Nest;
use crate::ui::report;

pub fn run(app: &App, nest: Nest, key: Option<String>, value: Option<String>) -> Result<()> {
    let record = app.record(&nest)?;
    match (key, value) {
        (None, _) => {
            println!("{}", report::heading(&app.name(&nest)?, &nest, app.home()));
            println!("{}", report::settings(&record.config, app.home()));
        }
        (Some(key), None) => println!("{}", record.config.get(Key::parse(&key)?, app.home())),
        (Some(key), Some(value)) => {
            let key = Key::parse(&key)?;
            let config = set(app, &nest, key, &value)?;
            println!("{} is {}", key.name(), config.shown(key, app.home()));
        }
    }
    Ok(())
}

/// Checks the whole configuration before any of it is kept.
pub fn set(app: &App, nest: &Nest, key: Key, value: &str) -> Result<NestConfig> {
    let before = app.record(nest)?.config;
    let after = changed(app, nest, key, value)?;
    if let Some(old) = before
        .base
        .as_ref()
        .filter(|old| after.base.as_ref() != Some(*old))
    {
        base::unlink(nest, old)?;
    }
    let kept = after.clone();
    app.change(nest, |record| {
        record.config = kept;
        Ok(())
    })?;
    Ok(after)
}

/// What the settings would be, checked and not kept.
pub fn changed(app: &App, nest: &Nest, key: Key, value: &str) -> Result<NestConfig> {
    let mut config = app.record(nest)?.config;
    config.set(key, value, app.home())?;
    if let Some(base) = &config.base {
        isolation::memory_of(base, nest, &config, &app.paths)?;
    }
    Ok(config)
}
