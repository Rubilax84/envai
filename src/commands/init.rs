use std::io::IsTerminal;
use std::path::Path;

use anyhow::{Result, bail};

use super::app::App;
use super::{InitArgs, login, profile, update, watch};
use crate::core::agent::AgentKind;
use crate::core::config::{Key, NestConfig};
use crate::core::fsutil::tilde;
use crate::core::isolation;
use crate::core::nest::{Nest, checked_root};
use crate::core::text::printable;
use crate::ui::{report, theme, wizard};

fn interactive(args: &InitArgs) -> bool {
    !args.yes && !args.preview && std::io::stdin().is_terminal() && std::io::stdout().is_terminal()
}

/// The dashboard's Own action already chose a private login. Only the CLI
/// needs to decide between that and connecting an existing profile.
pub fn guided(app: &App, mut args: InitArgs) -> Result<()> {
    let root = checked_root(args.folder.as_deref().unwrap_or(&app.cwd), &app.paths)?;
    let ask = interactive(&args);
    let mut customize = true;
    if ask
        && args.profile.is_none()
        && args.base.is_none()
        && args.channel.is_none()
        && !args.confine
        && !args.no_login
    {
        let profiles = app.profiles()?;
        let mut menu = cliclack::select(format!("Set up {}", printable(&tilde(&root, app.home()))))
            .item(
                (None::<String>, false),
                "Private Claude login",
                "Use current settings or defaults",
            )
            .item(
                (None::<String>, true),
                "Customize Claude",
                "Base folder, version and file access",
            );
        for p in profiles.list.iter().filter(|p| p.own_root().is_none()) {
            menu = menu.item(
                (Some(p.name.clone()), false),
                printable(&p.name),
                p.agent.agent().title(),
            );
        }
        (args.profile, customize) = menu.interact()?;
    }
    if let Some(name) = args.profile.as_deref() {
        let profiles = app.profiles()?;
        let p = profiles.named(name)?;
        if p.own_root().is_some_and(|own| own != root) {
            bail!("This profile belongs to another folder");
        }
        let summary = format!(
            "Use {} profile {} in {}{}",
            p.agent.agent().title(),
            printable(name),
            printable(&tilde(&root, app.home())),
            watch_planned(app)
        );
        if !approve(&summary, ask, args.preview)? {
            return Ok(());
        }
        profile::choose(app, Some(name.to_owned()), Some(root))?;
        watch_on(app);
        return Ok(());
    }
    private(app, args, customize).map(drop)
}

fn approve(summary: &str, ask: bool, preview: bool) -> Result<bool> {
    if preview {
        println!("Preview only. {summary}");
        return Ok(false);
    }
    if ask
        && !cliclack::confirm(format!("{summary}. Apply these changes?"))
            .initial_value(true)
            .interact()?
    {
        cliclack::outro("Nothing changed")?;
        return Ok(false);
    }
    Ok(true)
}

pub fn private(app: &App, args: InitArgs, customize: bool) -> Result<bool> {
    let root = checked_root(args.folder.as_deref().unwrap_or(&app.cwd), &app.paths)?;
    let nest = Nest::at(&root);
    let interactive = interactive(&args);
    if interactive {
        cliclack::intro(theme::banner(app.profiles()?.list.len()))?;
    }
    let config = choose(app, &nest, &args, interactive && customize)?;
    if let Some(base) = &config.base {
        isolation::memory_of(base, &nest, &config, &app.paths)?;
    }
    nest.refuse_if_tracked()?;
    refuse_if_planted(app, &nest)?;
    let summary = format!(
        "Private Claude in {} · channel {} · base {} · confined {}{}",
        printable(&tilde(&root, app.home())),
        config.channel,
        config
            .base
            .as_deref()
            .map(|p| printable(&tilde(p, app.home())))
            .unwrap_or_else(|| "none".into()),
        config.confine,
        watch_planned(app)
    );
    if !approve(&summary, interactive, args.preview)? {
        return Ok(false);
    }
    register(app, &nest, config)?;
    update::install(app, &nest, |message| match interactive {
        true => drop(cliclack::log::success(message)),
        false => println!("{message}"),
    })?;
    if interactive
        && !args.no_login
        && cliclack::confirm("Sign in now?")
            .initial_value(true)
            .interact()?
    {
        login::sign_in(app, &nest)?;
    }
    watch_on(app);
    finish(app, &root, interactive)?;
    Ok(true)
}

/// The watch turned on at the end of setting up, where it would be.
fn watch_on(app: &App) {
    if let Some(line) = watch::on_by_default(app) {
        println!("{line}");
    }
}

/// What the plan says of the watch, where setting up turns it on.
fn watch_planned(app: &App) -> &'static str {
    match watch::would_turn_on(app) {
        true => " · turns the watch on",
        false => "",
    }
}

/// A profile this user never made can carry hooks, and hooks run commands.
fn refuse_if_planted(app: &App, nest: &Nest) -> Result<()> {
    let known = app.store.load()?.nests.contains_key(nest.root());
    if !known && std::fs::symlink_metadata(nest.dir()).is_ok() {
        bail!(
            "{} is there already and you did not make it here: the folder was moved, copied or \
             downloaded. Look inside, then delete it and run envai init again",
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
        registry.folders.remove(nest.root());
        Ok(())
    })
}

fn finish(app: &App, root: &Path, interactive: bool) -> Result<()> {
    let message = report::start(root, &app.make_typing_work(), app.home(), AgentKind::Claude);
    match interactive {
        true => cliclack::outro(message)?,
        false => println!("{message}"),
    }
    Ok(())
}
