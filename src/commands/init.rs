use std::io::IsTerminal;
use std::path::Path;

use anyhow::{Result, bail};

use super::app::App;
use super::{InitArgs, login, update};
use crate::core::config::{Key, NestConfig};
use crate::core::fsutil::tilde;
use crate::core::isolation;
use crate::core::nest::{Nest, checked_root};
use crate::ui::{theme, wizard};

pub fn run(app: &App, args: InitArgs) -> Result<()> {
    let root = checked_root(args.folder.as_deref().unwrap_or(&app.cwd), &app.paths)?;
    let nest = Nest::at(&root);
    let interactive =
        !args.yes && std::io::stdin().is_terminal() && std::io::stdout().is_terminal();
    if interactive {
        cliclack::intro(theme::banner())?;
    }
    let config = choose(app, &nest, &args, interactive)?;
    if let Some(base) = &config.base {
        isolation::memory_of(base, &nest, &config, &app.paths)?;
    }
    nest.refuse_if_tracked()?;
    refuse_if_planted(app, &nest)?;
    register(app, &nest, config)?;
    update::install(app, &nest, |message| match interactive {
        true => drop(cliclack::log::success(message)),
        false => println!("{message}"),
    })?;
    if interactive {
        offer_hook(app)?;
    }
    if interactive
        && !args.no_login
        && cliclack::confirm("Sign in now?")
            .initial_value(true)
            .interact()?
    {
        login::sign_in(app, &nest)?;
    }
    finish(app, &root, interactive)
}

/// A profile this user never made can carry hooks, and hooks run commands.
fn refuse_if_planted(app: &App, nest: &Nest) -> Result<()> {
    let known = app.store.load()?.nests.contains_key(nest.root());
    if !known && std::fs::symlink_metadata(nest.dir()).is_ok() {
        bail!(
            "{} is there already and you did not make it here: the folder was moved, copied or \
             downloaded. Look inside, then delete it and run claude-nest init again",
            tilde(&nest.dir(), app.home())
        )
    }
    Ok(())
}

fn choose(app: &App, nest: &Nest, args: &InitArgs, interactive: bool) -> Result<NestConfig> {
    let registry = app.store.load()?;
    let mut config = registry
        .nests
        .get(nest.root())
        .map(|r| r.config.clone())
        .unwrap_or_default();
    if let Some(base) = &args.base {
        config.set(Key::Base, base, app.home())?;
    }
    if let Some(channel) = &args.channel {
        config.set(Key::Channel, channel, app.home())?;
    }
    if args.confine {
        config.confine = true;
    }
    if interactive {
        let asked = wizard::Asked {
            base: args.base.is_some(),
            channel: args.channel.is_some(),
            confine: args.confine,
        };
        wizard::ask(nest.root(), &mut config, &asked, app.home())?;
    }
    Ok(config)
}

fn register(app: &App, nest: &Nest, config: NestConfig) -> Result<()> {
    app.store.update(|registry| {
        let record = registry.nests.entry(nest.root().to_path_buf()).or_default();
        if let Some(old) = record
            .config
            .base
            .as_ref()
            .filter(|old| config.base.as_ref() != Some(*old))
        {
            crate::core::base::unlink(nest, old)?;
        }
        record.config = config;
        Ok(())
    })
}

fn offer_hook(app: &App) -> Result<()> {
    let Some(shell) = app.shell().filter(|shell| !shell.is_hooked(app.home())) else {
        return Ok(());
    };
    let rc = tilde(&shell.rc_file(app.home()), app.home());
    let question = format!("Add a line to {rc}, so typing claude here runs this one?");
    if cliclack::confirm(question).initial_value(true).interact()? {
        shell.add_hook(app.home())?;
        cliclack::log::success("Open a new terminal for it to take effect")?;
    }
    Ok(())
}

fn finish(app: &App, root: &Path, interactive: bool) -> Result<()> {
    let hooked = app.shell().is_some_and(|shell| shell.is_hooked(app.home()));
    let start = if hooked { "claude" } else { "claude-nest run" };
    let message = format!(
        "Start it in {} with {}",
        tilde(root, app.home()),
        theme::accent(start)
    );
    match interactive {
        true => cliclack::outro(message)?,
        false => println!("{message}"),
    }
    Ok(())
}
