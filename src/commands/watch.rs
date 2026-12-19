//! `envai watch`: the system starts envai when what an agent reads by
//! itself changes, and moves eligible items flagged by rules. Turning it on and
//! off, and putting back what it moved, is for a person at the terminal.

use std::io::IsTerminal;
use std::time::{Duration, Instant, SystemTime};

use anyhow::{Result, bail};
use clap::Subcommand;

use super::app::App;
use crate::core::identity::SystemLogins;
use crate::core::scan::choose::{self, Ground};
use crate::core::scan::settings::{Choice, Settings};
use crate::core::watch::state::State;
use crate::core::watch::sweep::{self, Survey, Watched};
use crate::core::watch::{click, lock, log, notify, quarantine, refused, told};
use crate::ui::watch as said;

mod setup;

pub use setup::{check, on_by_default, refresh, repoint, would_turn_on};
use setup::{service, watched};
pub(super) use setup::{started, turn_on, uninstall};

/// The longest a run judges for.
const JUDGING: Duration = Duration::from_secs(600);

#[derive(Subcommand)]
pub enum WatchVerb {
    /// Show what a first run would move, then, if you say so, turn it on
    On,
    /// Turn it off
    Off,
    /// Put back what the watch moved, and trust it as it is
    Restore { id: String },
    /// Delete what the watch moved for good; this cannot be undone
    Forget { id: String },
}

pub fn run(app: &App, what: Option<WatchVerb>, run: bool, dry: bool) -> Result<()> {
    match (what, run) {
        (_, true) if dry => {
            println!("{}", said::plan(&surveyed(app, true)?, app.home()));
            Ok(())
        }
        (_, true) => watch_once(app),
        (None, false) => status(app),
        (Some(WatchVerb::On), _) => on(app),
        (Some(WatchVerb::Off), _) => off(app),
        (Some(WatchVerb::Restore { id }), _) => restore(app, &id),
        (Some(WatchVerb::Forget { id }), _) => forget(app, &id),
    }
}

fn a_person() -> Result<()> {
    match std::io::stdin().is_terminal() && std::io::stderr().is_terminal() {
        true => Ok(()),
        false => bail!(said::NOT_A_PERSON),
    }
}

/// Every profile read and judged as a run would; nothing moved.
/// What a run would do. `judged`: whether the judge looks too; only the
/// watch's own run in the background waits for it, since judging a backlog
/// can take minutes and a person waits on everything else.
pub(super) fn surveyed(app: &App, judged: bool) -> Result<Survey> {
    let settings = Settings::load(&app.paths.config_dir);
    let logins = SystemLogins::here(app.home());
    let ground = Ground {
        home: app.home(),
        path: std::env::var_os("PATH"),
        logins: &logins,
    };
    let judges = |each: &Watched| match asks_judge(judged, &settings.judge) {
        true => choose::judge(&settings, each.agent, &each.profile, &ground),
        false => None,
    };
    let until = Instant::now() + JUDGING;
    let config_dir = &app.paths.config_dir;
    Ok(sweep::survey(
        config_dir,
        app.home(),
        &watched(app)?,
        &judges,
        &|| choose::stand_in(&ground),
        until,
    ))
}

/// Whether a survey asks the judge: only one that may wait for it, and only
/// when the judge is not off.
fn asks_judge(judged: bool, choice: &Choice) -> bool {
    judged && *choice != Choice::Off
}

/// `envai watch --run`, as the system starts it.
fn watch_once(app: &App) -> Result<()> {
    let config_dir = &app.paths.config_dir;
    let Some(_held) = lock::take(config_dir)? else {
        return log::append(config_dir, SystemTime::now(), said::BUSY);
    };
    let started = Instant::now();
    let survey = surveyed(app, true)?;
    let done = sweep::apply(config_dir, &survey, SystemTime::now());
    let mut line = said::logged(&survey, &done, app.home(), started.elapsed());
    let (before, now) = (told::before(config_dir), told::of(&survey, &done));
    let new = |unit: &std::path::Path| told::is_new(&before, &now, unit);
    let shown = said::notice(&survey, &done, app.home(), new).map(|notice| {
        let click = on_click(config_dir);
        notify::tell(&notice, click.as_deref())
    });
    if let Some(how) = shown.as_ref().and_then(said::how_shown) {
        line.push_str(&format!("; {how}"));
    }
    log::append(config_dir, SystemTime::now(), &line)?;
    if let Some(shown) = &shown {
        refused::keep(config_dir, shown.refused.as_deref())?;
    }
    told::keep(config_dir, &now)?;
    sweep::remember(config_dir, &survey, &done)
}

/// What a click on a notice runs, on macOS: this envai's watch in Terminal.
/// None where the file for it could not be written; the notice is still
/// shown.
fn on_click(config_dir: &std::path::Path) -> Option<String> {
    let macos = cfg!(target_os = "macos");
    let envai = std::env::current_exe().ok()?;
    macos
        .then(|| click::prepared(config_dir, &envai).ok())
        .flatten()
}

fn on(app: &App) -> Result<()> {
    a_person()?;
    println!("{}", said::plan(&surveyed(app, false)?, app.home()));
    let yes = cliclack::confirm(said::QUESTION)
        .initial_value(false)
        .interact()?;
    if !yes {
        println!("{}", said::NOTHING_INSTALLED);
        return Ok(());
    }
    println!("{}", turn_on(app)?);
    Ok(())
}

fn off(app: &App) -> Result<()> {
    a_person()?;
    uninstall(app)?;
    println!("{}", said::OFF);
    Ok(())
}

fn status(app: &App) -> Result<()> {
    let config_dir = &app.paths.config_dir;
    let on = State::load(config_dir).is_some();
    let installed = service(app).installed_binary();
    let same = installed.map(|binary| started(app).is_ok_and(|this| this.path == binary));
    let last = log::last(config_dir);
    let kept = quarantine::list(config_dir);
    println!(
        "{}",
        said::status(
            on,
            same,
            last.as_deref(),
            &kept,
            &sweep::left(config_dir),
            app.home()
        )
    );
    if let Some(why) = refused::last(config_dir) {
        println!("{}", said::refused(&why));
    }
    Ok(())
}

fn restore(app: &App, id: &str) -> Result<()> {
    a_person()?;
    let config_dir = &app.paths.config_dir;
    let home = app.home();
    let manifest = quarantine::load(config_dir, id)?;
    println!("{}", said::manifest(&manifest, home));
    let question = said::restore_question(&manifest.original, home);
    let mut yes = cliclack::confirm(question)
        .initial_value(false)
        .interact()?;
    let changed = quarantine::changed(config_dir, id, &manifest);
    if yes && !changed.is_empty() {
        println!("{}", said::changed(&changed));
        yes = cliclack::confirm(said::CHANGED_QUESTION)
            .initial_value(false)
            .interact()?;
    }
    if !yes {
        println!("{}", said::untouched(home, &manifest.original));
        return Ok(());
    }
    let original = quarantine::restore(config_dir, id)?;
    println!("{}", said::restored(&original, home));
    Ok(())
}

fn forget(app: &App, id: &str) -> Result<()> {
    a_person()?;
    let config_dir = &app.paths.config_dir;
    let home = app.home();
    let manifest = quarantine::load(config_dir, id)?;
    println!("{}", said::manifest(&manifest, home));
    println!("{}", said::NO_UNDO);
    let question = said::forget_question(&manifest.original, home);
    let yes = cliclack::confirm(question)
        .initial_value(false)
        .interact()?;
    if !yes {
        println!("{}", said::untouched(home, &manifest.original));
        return Ok(());
    }
    quarantine::forget(config_dir, id)?;
    println!("{}", said::forgotten(&manifest.original, home));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_watch_run_waits_for_the_judge() {
        assert!(asks_judge(true, &Choice::Auto), "the run judges");
        assert!(!asks_judge(true, &Choice::Off), "a judge that is off");
        assert!(
            !asks_judge(false, &Choice::Auto),
            "watch on and the dashboard never wait for a backlog"
        );
    }
}
