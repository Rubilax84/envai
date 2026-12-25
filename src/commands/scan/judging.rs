//! The second opinion as a command asks for it: who may be sent the files
//! here, the judge that leaves, and what a person is told of either.

use std::ffi::OsString;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};

use anyhow::Result;

use super::super::app::App;
use crate::core::agent::AgentKind;
use crate::core::identity::SystemLogins;
use crate::core::judge_rules::{JudgeRules, Reader};
use crate::core::paths::Paths;
use crate::core::registry::Registry;
use crate::core::scan::allowed::Allowed;
use crate::core::scan::choose::{self, Ground};
use crate::core::scan::judge::Model;
use crate::core::scan::opinion::{self, Budget};
use crate::core::scan::settings::Settings;
use crate::core::scan::told::{self, Noting};
use crate::core::scan::{Report, Trusted, escaped};
use crate::ui::checking::Checking;
use crate::ui::scan as said;

/// An agent as it starts, or as it is looked at as if it did.
#[derive(Clone, Copy)]
pub struct Starting<'a> {
    pub agent: AgentKind,
    pub profile: &'a Path,
    pub cwd: &'a Path,
    pub args: &'a [OsString],
}

/// How a judge is asked: within `budget`; whether the computer's setting is
/// the one nobody chose (`by_default`); and what it does shown on `shown`
/// while it runs.
pub struct Asking<'a> {
    pub budget: Budget,
    pub by_default: bool,
    pub shown: Option<&'a Checking>,
}

/// A report with the second opinion in it.
pub struct Judged {
    pub report: Report,
    /// Whether nobody chose the judge, for the computer or for the files here.
    pub by_default: bool,
    /// Why nobody was sent files that no judge has looked at, where a
    /// profile's word kept them back.
    pub kept_back: Option<String>,
}

/// The report with the second opinion's findings added, as the settings and
/// the profiles ask for: nothing more where the judge is off. Of one that is
/// on by default a person at a terminal is told once that it asked.
pub fn judged(
    app: &App,
    settings: &Settings,
    starting: &Starting,
    mut report: Report,
    asking: Asking,
) -> Judged {
    let logins = SystemLogins::here(app.home());
    let ground = ground(app, &logins);
    let allowed = allowed(app, starting, &report);
    let by_default = asking.by_default && allowed == Allowed::Anybody;
    let config_dir = &app.paths.config_dir;
    let mut kept_back = None;
    match choose::judge(
        settings,
        &allowed,
        starting.agent,
        starting.profile,
        &ground,
    ) {
        None => {}
        Some(Ok(judge)) => {
            let stand_in = || choose::stand_in(&allowed, &ground);
            let noting = Noting::new(&*judge);
            if let Some(checking) = asking.shown {
                checking.judging(&judge.id());
            }
            let trusted = Trusted::load(config_dir);
            let added = opinion::routed(
                &noting,
                &stand_in,
                &report.read,
                &trusted,
                config_dir,
                starting.profile,
                asking.budget,
            );
            if let Some(checking) = asking.shown {
                checking.stop();
            }
            if by_default {
                tell_once(config_dir, &noting);
            }
            report.add_untrusted(added, &trusted);
        }
        Some(Err(why)) if allowed == Allowed::Anybody => {
            let finding = opinion::unavailable(starting.profile, &why);
            report.findings.push(finding);
        }
        Some(Err(why)) => {
            // What a judge said before is known here, whoever may be sent it.
            let trusted = Trusted::load(config_dir);
            let kept = opinion::kept(&report.read, &trusted, config_dir);
            report.add_untrusted(kept.found, &trusted);
            kept_back = (kept.unjudged > 0).then_some(why);
        }
    }
    Judged {
        report,
        by_default,
        kept_back,
    }
}

/// Why no judge may be sent the files of `report`, where a profile's word
/// keeps them back; none is asked.
pub fn refused(app: &App, starting: &Starting, report: &Report) -> Option<String> {
    let allowed = allowed(app, starting, report);
    if allowed == Allowed::Anybody {
        return None;
    }
    let logins = SystemLogins::here(app.home());
    let ground = ground(app, &logins);
    let settings = settings(app);
    choose::judge(
        &settings,
        &allowed,
        starting.agent,
        starting.profile,
        &ground,
    )?
    .err()
}

/// What there is on this computer to ask a judge with.
pub fn ground<'a>(app: &'a App, logins: &'a SystemLogins) -> Ground<'a> {
    Ground {
        home: app.home(),
        path: std::env::var_os("PATH"),
        logins,
    }
}

fn allowed(app: &App, starting: &Starting, report: &Report) -> Allowed {
    let terminal = |agent| app.named_by(agent);
    allowed_by(app.store.load(), &app.paths, &terminal, starting, report)
}

/// Who may be sent the files of `report`, by the profiles' own word. Where
/// their list cannot be read nobody may: one of them can have said so.
fn allowed_by(
    registry: Result<Registry>,
    paths: &Paths,
    terminal: &dyn Fn(AgentKind) -> Option<PathBuf>,
    starting: &Starting,
    report: &Report,
) -> Allowed {
    let registry = match registry {
        Ok(registry) => registry,
        Err(error) => return Allowed::Nobody(escaped(&format!("{error:#}"))),
    };
    let Some(rules) = JudgeRules::of(&registry, paths, terminal) else {
        return Allowed::Anybody;
    };
    let instructions = starting.agent.instructions();
    let named = instructions.named(starting.args, starting.cwd);
    let reader = Reader {
        agent: starting.agent,
        profile: starting.profile,
    };
    rules.at_start(reader, starting.cwd, &named.projects, &report.read)
}

/// The person at the terminal told, the first time a judge on by default
/// was asked anything, who it is and how to turn it off.
fn tell_once(config_dir: &Path, noting: &Noting) {
    let terminal = std::io::stderr().is_terminal();
    if terminal && noting.was_asked() && !told::is_told(config_dir) {
        eprintln!("{}", said::judge_on(&noting.id()));
        let _ = told::told(config_dir);
    }
}

/// The scan's settings for a run that goes on whatever they are: where they
/// cannot be read no judge is asked, and the person is told.
pub fn settings(app: &App) -> Settings {
    let (settings, why) = Settings::or_off(&app.paths.config_dir);
    if let Some(why) = why {
        eprintln!("envai: no judge is asked, as its settings are not known: {why:#}");
    }
    settings
}

#[cfg(test)]
mod tests {
    use anyhow::anyhow;

    use super::*;

    #[test]
    fn a_list_that_cannot_be_read_leaves_nobody_and_one_without_rules_anybody() {
        let home = Path::new("/h");
        let paths = Paths::new(home, None);
        let starting = Starting {
            agent: AgentKind::Codex,
            profile: home,
            cwd: home,
            args: &[],
        };
        let of = |list| allowed_by(list, &paths, &|_| None, &starting, &Report::default());
        assert_eq!(of(Ok(Registry::default())), Allowed::Anybody);
        let why = "nests.json is not readable\u{1b}".to_owned();
        let Allowed::Nobody(said) = of(Err(anyhow!(why))) else {
            panic!("somebody may be sent them");
        };
        assert!(said.starts_with("nests.json is not readable"), "{said}");
        assert!(!said.contains('\u{1b}'), "{said:?}");
    }
}
