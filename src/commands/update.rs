use std::cell::RefCell;

use anyhow::Result;

use super::app::App;
use super::config;
use crate::core::config::Key;
use crate::core::fsutil::tilde;
use crate::core::install::verify;
use crate::core::nest::Nest;
use crate::core::release::{Channel, Version};
use crate::ui::progress::InstallBar;

/// Also the way back from a damaged install: it puts the same version in
/// again when the one in the folder is not intact.
pub fn run(app: &App, nest: &Nest, version: Option<&str>) -> Result<()> {
    if let Some(version) = version {
        config::set(app, nest, Key::Channel, version)?;
    }
    install(app, nest, |message| println!("{message}"))?;
    app.make_typing_work();
    Ok(())
}

/// The same for a caller who has a place of its own for what is said: a line
/// on the terminal would lie there when the dashboard is long gone.
pub fn quietly(app: &App, nest: &Nest) -> Result<String> {
    let said = RefCell::new("Claude is up to date".to_owned());
    install(app, nest, |message| *said.borrow_mut() = message.into())?;
    app.make_typing_work();
    Ok(said.into_inner())
}

/// A shared profile can be used before anybody installed a Claude for it, and
/// one that follows the usual Claude is brought to its version. The output
/// belongs to the Claude that starts next.
pub fn make_ready(app: &App, nest: &Nest) -> Result<()> {
    let record = app.record(nest)?;
    let put_in = || install(app, nest, |message| eprintln!("{message}"));
    match &record.installed {
        None if nest.is_shared() => put_in(),
        Some(installed) if record.lags_behind(app.paths.usual_version().as_ref()) => {
            if let Err(error) = put_in() {
                let version = &installed.version;
                eprintln!("envai: Claude {version} starts, a new one was not installed: {error:#}");
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

/// `say` is how the caller speaks: a plain line, or a step of the wizard.
pub fn install(app: &App, nest: &Nest, say: impl Fn(&str)) -> Result<()> {
    nest.create()?;
    let record = app.record(nest)?;
    let installer = app.installer()?;
    let version = record
        .config
        .channel
        .version(app.paths.usual_version(), installer.releases.source)?;
    let intact = record
        .installed
        .as_ref()
        .is_some_and(|installed| installed.version == version && verify(nest, installed).is_ok());
    if intact {
        say(&already(&version, &record.config.channel));
        return Ok(());
    }
    let bar = InstallBar::default();
    let installed = installer.install(nest, &version, &bar).inspect_err(|_| {
        bar.fail("Claude was not installed");
    })?;
    app.change(nest, |record| {
        record.installed = Some(installed);
        Ok(())
    })?;
    if let Some(old) = record.installed
        && !app.store.load()?.uses(&old.version)
    {
        installer.forget(&old.version);
    }
    let done = match nest.is_shared() {
        true => format!("Claude {version} is ready"),
        false => format!("Claude {version} is in {}", tilde(nest.root(), app.home())),
    };
    bar.finish(&done, say);
    Ok(())
}

fn already(version: &Version, channel: &Channel) -> String {
    match channel {
        Channel::Usual => {
            format!("Claude {version} is already here, the same as your usual Claude")
        }
        Channel::Pinned(_) => format!("Claude {version} is already installed"),
        named => format!("Claude {version} is already the newest in {named}"),
    }
}
