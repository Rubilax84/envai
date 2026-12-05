//! `envai install`: a Claude version into envai's store, or a program by
//! its own installer.

use anyhow::Result;

use super::app::App;
use crate::core::fsutil::tilde;
use crate::core::program::{Program, Tool};
use crate::core::release::Channel;
use crate::ui::progress::InstallBar;

pub fn run(app: &App, program: &str) -> Result<()> {
    match program.parse()? {
        Program::Claude(channel) => claude(app, &channel.unwrap_or(Channel::Stable)),
        Program::Tool(tool) => self::tool(app, tool),
    }
}

/// Kept checked and signed, the way `update` installs one, where any
/// profile takes it from at once.
fn claude(app: &App, channel: &Channel) -> Result<()> {
    let installer = app.installer()?;
    let version = channel.version(None, installer.releases.source)?;
    let bar = InstallBar::default();
    installer
        .keep(&version, &bar)
        .inspect_err(|_| bar.fail("Claude was not installed"))?;
    bar.finish(&format!("Claude {version} is in envai's store"), |said| {
        println!("{said}")
    });
    println!("Put it in a profile: envai update <profile> --to {version}");
    Ok(())
}

/// What is already here is left as it is: `envai upgrade` and the program's
/// own installer bring a newer one.
fn tool(app: &App, tool: Tool) -> Result<()> {
    let path = std::env::var_os("PATH");
    let title = tool.title();
    if let Some(found) = tool.found(path.clone(), app.home()) {
        println!("{title} is already here: {}", tilde(&found, app.home()));
        return Ok(());
    }
    let getting = tool.getting(path.clone());
    println!("Installing {title}: {}", getting.line());
    getting.run(path.clone(), app.home())?;
    match tool.found(path, app.home()) {
        Some(found) => println!("{title} is here: {}", tilde(&found, app.home())),
        None => println!("{title} is installed; a new terminal finds it"),
    }
    Ok(())
}
