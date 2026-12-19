//! Setting the watch's unit up with the system, and keeping it pointed at
//! the envai there is: turned on by a person or by `envai init`, turned off
//! by a person, set up again where profiles or envai itself changed.

use std::io::IsTerminal;
use std::path::Path;

use anyhow::{Context, Result};

use super::whose;
use crate::commands::app::App;
use crate::core::watch::binary::{self, Started};
use crate::core::watch::service::{self, Plan, Service};
use crate::core::watch::state::State;
use crate::core::watch::sweep::{self, Watched};
use crate::core::watch::{log, notifier};
use crate::ui::watch as said;

/// What the watch's runs are given of the environment they were set up in.
const KEPT: [&str; 2] = ["PATH", whose::LIST];

/// Where the watch was turned on, set up again for the profiles there are
/// now; said, not failed, where it cannot be.
pub fn refresh(app: &App) {
    if State::load(&app.paths.config_dir).is_some()
        && let Err(error) = install(app)
    {
        eprintln!("envai: the watch could not be set up again: {error:#}");
    }
}

/// Before an agent starts: one line where the watch was turned on but its
/// unit is gone, changed, or starts another envai.
pub fn check(app: &App) {
    let Some(state) = State::load(&app.paths.config_dir) else {
        return;
    };
    let this = started(app).map(|it| it.path).unwrap_or_default();
    if state.tampered(&this) {
        eprintln!("{}", said::TAMPERED);
    }
}

/// What the unit starts for this envai: the stable path that leads to it.
pub(in crate::commands) fn started(app: &App) -> Result<Started> {
    let program = std::env::current_exe().and_then(|program| program.canonicalize());
    let program = program.context("cannot tell where this envai is")?;
    Ok(started_as(app, &program))
}

fn started_as(app: &App, program: &Path) -> Started {
    binary::stable(program, app.home(), |path| path.canonicalize().ok())
}

pub(super) fn service(app: &App) -> Box<dyn Service> {
    service::here(app.home(), None)
}

pub(super) fn watched(app: &App) -> Result<Vec<Watched>> {
    let profiles = app.profiles()?.list.into_iter();
    let watched = profiles.map(|profile| Watched {
        agent: profile.agent,
        profile: profile.home,
    });
    Ok(watched.collect())
}

/// The watch set up for the profiles there are now, and noted as on; how
/// many places it reads.
pub(in crate::commands) fn install(app: &App) -> Result<usize> {
    install_as(app, &started(app)?.path)
}

/// The same, the unit starting `binary`. Another list's watch is not
/// replaced.
fn install_as(app: &App, binary: &Path) -> Result<usize> {
    whose::refuse_anothers(app)?;
    let binary = binary.to_path_buf();
    let paths = sweep::watch_paths(&watched(app)?, app.home());
    let env = KEPT
        .iter()
        .filter_map(|name| Some((name.to_string(), std::env::var(name).ok()?)));
    let plan = Plan {
        binary: binary.clone(),
        paths,
        env: env.collect(),
    };
    let service = service(app);
    service.install(&plan)?;
    State::of(&binary, &service.unit_file())?.save(&app.paths.config_dir)?;
    Ok(plan.paths.len())
}

/// As a person turns the watch on: `terminal-notifier` installed where it
/// is missing on macOS, and what to say of it.
fn with_notifier() -> Option<String> {
    said::notifier(&notifier::ensure_here())
}

/// The watch turned on by a person, from the command or the dashboard, with
/// `terminal-notifier`; what to say of it.
pub(in crate::commands) fn turn_on(app: &App) -> Result<String> {
    let on = said::on(install(app)?);
    Ok(match with_notifier() {
        Some(notifier) => format!("{on}\n{notifier}"),
        None => on,
    })
}

/// The watch's unit removed, and noted as turned off by a person: setting
/// envai up does not turn it on again. Another list's unit stays; what to
/// say of it.
pub(in crate::commands) fn turn_off(app: &App) -> Result<&'static str> {
    let anothers = whose::another(app).is_some();
    if !anothers {
        service(app).remove()?;
    }
    State::turned_off(&app.paths.config_dir)?;
    Ok(match anothers {
        true => said::OFF_BUT_ANOTHERS,
        false => said::OFF,
    })
}

/// Whether setting envai up turns the watch on: it is not on, no person
/// turned it off, and it never ran. One that ran and is not on was turned
/// off by an envai that kept no note of it. Nor where `held_back` says why.
pub fn would_turn_on(app: &App) -> bool {
    never_set(app) && held_back(app).is_none()
}

fn never_set(app: &App) -> bool {
    let config_dir = &app.paths.config_dir;
    State::load(config_dir).is_none()
        && !State::is_turned_off(config_dir)
        && !log::has_run(config_dir)
}

/// Why the watch is not turned on without being asked for: a moved list is
/// for trying envai, and the watch is the whole computer's; or it is
/// another list's already.
fn held_back(app: &App) -> Option<String> {
    if app.paths.moved.is_some() {
        return Some(said::NOT_FOR_A_MOVED_LIST.into());
    }
    let refused = whose::refuse_anothers(app).err()?;
    Some(said::not_turned_on(&format!("{refused:#}")))
}

/// At the end of setting envai up: the watch turned on where it would be,
/// with no question, as it only makes things safer; what to say of it.
/// Where the system will not have it, envai is set up all the same.
pub fn on_by_default(app: &App) -> Option<String> {
    if !never_set(app) {
        return None;
    }
    if let Some(why) = held_back(app) {
        return Some(why);
    }
    let started = match started(app) {
        Ok(started) => started,
        Err(error) => return Some(said::not_on(&format!("{error:#}"))),
    };
    match install_as(app, &started.path) {
        Ok(_) => {
            let on = said::on_by_default(&started, app.home());
            // Software is installed for a person at a terminal, not for a
            // script or an agent setting envai up.
            let at_terminal = std::io::stdin().is_terminal();
            let notifier = at_terminal.then(with_notifier).flatten();
            Some(notifier.map_or(on.clone(), |notifier| format!("{on}\n{notifier}")))
        }
        Err(error) => Some(said::not_on(&format!("{error:#}"))),
    }
}

/// After envai was replaced by `program`: the unit pointed at it, where
/// the watch is on and the path it starts changed.
pub fn repoint(app: &App, program: &Path) {
    let state = State::load(&app.paths.config_dir);
    let program = program
        .canonicalize()
        .unwrap_or_else(|_| program.to_path_buf());
    if let Some(started) = moved(state.as_ref(), started_as(app, &program))
        && let Err(error) = install_as(app, &started.path)
    {
        eprintln!("envai: the watch could not be set up again: {error:#}");
    }
}

/// `started`, where the watch is on and its unit starts another envai.
fn moved(state: Option<&State>, started: Started) -> Option<Started> {
    let on = state?;
    (started.path != on.binary).then_some(started)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_upgrade_points_the_unit_anew_only_where_the_path_changed() {
        let state = State {
            binary: "/opt/homebrew/bin/envai".into(),
            unit: "/u".into(),
            size: 1,
            modified: 2,
            modified_nanos: 3,
        };
        let same = Started {
            path: "/opt/homebrew/bin/envai".into(),
            built: false,
        };
        assert_eq!(moved(None, same.clone()), None, "off: left off");
        assert_eq!(moved(Some(&state), same), None);
        let cargo = Started {
            path: "/h/.cargo/bin/envai".into(),
            built: false,
        };
        assert_eq!(moved(Some(&state), cargo.clone()), Some(cargo.clone()));
        assert_eq!(moved(None, cargo), None, "off, wherever envai went");
    }
}
