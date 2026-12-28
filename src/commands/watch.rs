//! `envai watch`: the system starts envai when what an agent reads by
//! itself changes, and moves eligible items flagged by rules. Turning it on and
//! off, and putting back what it moved, is for a person at the terminal.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use anyhow::{Context, Result, bail};
use clap::Subcommand;

use super::app::App;
use super::ask::{a_person, at_terminal};
use super::scan;
use crate::core::asker::{self, Asker, Said};
use crate::core::identity::SystemLogins;
use crate::core::judge_rules::JudgeRules;
use crate::core::scan::choose;
use crate::core::scan::settings::{Choice, Settings};
use crate::core::watch::notify::Shown;
use crate::core::watch::quarantine::Manifest;
use crate::core::watch::readers::Readers;
use crate::core::watch::shares::Shares;
use crate::core::watch::state::State;
use crate::core::watch::sweep::{self, Share, Survey, Watched};
use crate::core::watch::{click, lock, log, notify, quarantine, refused, told};
use crate::ui::watch as said;

mod moved;
mod setup;
mod whose;

pub use moved::tell as tell_moved;
use setup::watched;
pub use setup::{check, on_by_default, refresh, repoint, would_turn_on};
pub(super) use setup::{started, turn_off, turn_on};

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

/// What a run would do: every profile read and judged as one would, nothing
/// moved. `judged`: whether the judge looks too; only the watch's own run in
/// the background waits for it, since judging a backlog can take minutes and
/// a person waits on everything else.
pub(super) fn surveyed(app: &App, judged: bool) -> Result<Survey> {
    survey_of(app, &watched(app)?, judged)
}

fn survey_of(app: &App, watched: &[Watched], judged: bool) -> Result<Survey> {
    let settings = settings_for(judged, || scan::settings(app));
    let logins = SystemLogins::here(app.home());
    let ground = scan::ground(app, &logins);
    let config_dir = &app.paths.config_dir;
    let registry = app.store.load()?;
    // No terminal started the watch, and what one names is for a start there.
    let nothing_named = |_| None;
    let rules = settings
        .as_ref()
        .and_then(|_| JudgeRules::of(&registry, &app.paths, &nothing_named));
    let shares = Shares::of(rules, watched, |each| {
        sweep::read_by(each, app.home(), config_dir)
    });
    let judges = |each: &Watched, files: &[PathBuf]| {
        let Some(settings) = &settings else {
            return Vec::new();
        };
        let split = shares.split(each, files).into_iter();
        let judged = split.filter_map(|(allowed, files)| {
            let judge = choose::judge(settings, &allowed, each.agent, &each.profile, &ground)?;
            Some(Share {
                files,
                allowed,
                judge,
            })
        });
        judged.collect()
    };
    let until = Instant::now() + JUDGING;
    Ok(sweep::survey(
        config_dir,
        app.home(),
        watched,
        &judges,
        &|allowed| choose::stand_in(allowed, &ground),
        until,
    ))
}

/// The settings a survey asks a judge by: none where it may not wait for one,
/// or the judge is off. They are read only where it may: the dashboard's screen
/// is no place for what is said of those that cannot be.
fn settings_for(judged: bool, read: impl FnOnce() -> Settings) -> Option<Settings> {
    judged
        .then(read)
        .filter(|settings| settings.judge != Choice::Off)
}

/// `envai watch --run`, as the system starts it. However it goes, it leaves
/// one line in the log: nobody sees what it prints, and without one the last
/// good run would go on being shown as the last.
fn watch_once(app: &App) -> Result<()> {
    let config_dir = &app.paths.config_dir;
    let (line, ended) = checked(app).unwrap_or_else(|error| (said::failed(&error), Err(error)));
    let logged = log::append(config_dir, SystemTime::now(), &line);
    ended.and(logged)
}

/// One run: its line for the log, and what went wrong once it had moved what
/// it had to. An error is a run that moved nothing.
fn checked(app: &App) -> Result<(String, Result<()>)> {
    let config_dir = &app.paths.config_dir;
    let Some(_held) = lock::take(config_dir)? else {
        return Ok((said::BUSY.into(), Ok(())));
    };
    let started = Instant::now();
    let watched = watched(app)?;
    let survey = survey_of(app, &watched, true)?;
    // Who reads what is asked before it is gone, and only where it may go.
    let readers = match survey.moves.is_empty() {
        true => Readers::default(),
        false => Readers::of(&watched, app.home()),
    };
    let done = sweep::apply(config_dir, app.home(), &survey, SystemTime::now());
    let mut line = said::logged(&survey, &done, app.home(), started.elapsed());
    let (before, now) = (told::before(config_dir), told::of(&survey, &done));
    let new = |unit: &std::path::Path| told::is_new(&before, &now, unit);
    let shown = said::notice(&survey, &done, app.home(), new).map(|notice| {
        let asker = Asker::load(config_dir);
        if asker.is_some_and(|asker| asker.takes(&said::told(&notice), asker::TO_TAKE)) {
            return Shown::elsewhere();
        }
        let click = on_click(config_dir);
        notify::tell(&notice, click.as_deref())
    });
    if let Some(how) = shown.as_ref().and_then(said::how_shown) {
        line.push_str(&format!("; {how}"));
    }
    // Each is kept whether or not another could be.
    let kept = [
        shown.map_or(Ok(()), |shown| {
            refused::keep(config_dir, shown.refused.as_deref())
        }),
        told::keep(config_dir, &now),
        moved::keep(config_dir, &done, &readers),
        sweep::remember(config_dir, &survey, &done),
    ];
    let kept: Result<()> = kept.into_iter().collect();
    if let Err(error) = &kept {
        line.push_str(&format!("; {}", said::not_kept(error)));
    }
    Ok((line, kept))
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
    a_person(said::NOT_A_PERSON)?;
    whose::refuse_anothers(app)?;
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
    a_person(said::NOT_A_PERSON)?;
    println!("{}", turn_off(app)?);
    Ok(())
}

fn status(app: &App) -> Result<()> {
    let config_dir = &app.paths.config_dir;
    let on = State::load(config_dir).is_some();
    let installed = whose::installed(app);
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

/// Reads only, so an agent may too: it is what `status` says.
pub fn print_json(app: &App) -> Result<()> {
    let config_dir = &app.paths.config_dir;
    let told = said::json(
        State::load(config_dir).is_some(),
        log::last(config_dir).as_deref(),
        &quarantine::list(config_dir)
            .into_iter()
            .map(|(id, manifest)| kept(config_dir, id, manifest))
            .collect::<Vec<_>>(),
        &sweep::left(config_dir),
        Asker::load(config_dir).as_ref(),
    );
    println!("{}", serde_json::to_string_pretty(&told)?);
    Ok(())
}

fn kept(config_dir: &Path, id: String, manifest: Manifest) -> said::Kept {
    let links = quarantine::links(config_dir, &id, &manifest);
    said::Kept {
        id,
        manifest,
        links,
    }
}

fn restore(app: &App, id: &str) -> Result<()> {
    if !at_terminal() {
        return restore_from_afar(app, id);
    }
    let config_dir = &app.paths.config_dir;
    let home = app.home();
    let manifest = quarantine::load(config_dir, id)?;
    println!("{}", said::manifest(&manifest, home));
    // Before a yes is asked for that could do nothing.
    if quarantine::is_taken(&manifest.original) {
        bail!(said::taken(&manifest.original, home))
    }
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
    let back = quarantine::restore(config_dir, id, &manifest)?;
    println!("{}", said::restored(&back, home));
    Ok(())
}

/// Where no person is at a terminal: whoever the person let ask in envai's
/// place asks them. Only what is as it was moved can be put back so.
fn restore_from_afar(app: &App, id: &str) -> Result<()> {
    let config_dir = &app.paths.config_dir;
    let home = app.home();
    let asker = Asker::load(config_dir).context(said::NOT_A_PERSON)?;
    let manifest = quarantine::load(config_dir, id)?;
    if quarantine::is_taken(&manifest.original) {
        bail!(said::taken(&manifest.original, home))
    }
    let changed = quarantine::changed(config_dir, id, &manifest);
    if !changed.is_empty() {
        bail!(said::changed(&changed))
    }
    let kept = kept(config_dir, id.to_owned(), manifest);
    let answer = asker.ask(&said::restore_asked(&kept), asker::TO_ANSWER);
    let manifest = kept.manifest;
    match answer.context("no answer came, so nothing was moved back")? {
        Said::Deny => bail!(said::untouched(home, &manifest.original)),
        Said::Allow => {
            let back = quarantine::restore_unchanged(config_dir, id, &manifest)?;
            println!("{}", said::restored(&back, home));
            Ok(())
        }
    }
}

fn forget(app: &App, id: &str) -> Result<()> {
    a_person(said::NOT_A_PERSON)?;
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
        let set = |judge: Choice| Settings {
            judge,
            ..Settings::default()
        };
        let run = settings_for(true, || set(Choice::Auto));
        assert_eq!(run.unwrap().judge, Choice::Auto, "the run judges");
        let off = settings_for(true, || set(Choice::Off));
        assert!(off.is_none(), "a judge that is off");
        // Watch on and the dashboard never wait for a backlog.
        let screen = settings_for(false, || panic!("the settings were read"));
        assert!(screen.is_none());
    }
}
