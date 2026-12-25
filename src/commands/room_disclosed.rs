//! What `envai room start` says of each member before it starts: what it can
//! read, who is given that, and what of the project it starts unheld.

use std::fs;
use std::path::{Path, PathBuf};

use super::app::App;
use super::{room_limits, run};
use crate::core::agent::AgentKind;
use crate::core::config::NestConfig;
use crate::core::confine::open_to_tools;
use crate::core::fsutil::tilde;
use crate::core::room::entry::Member;
use crate::core::room::guests;
use crate::core::room::reach::{Reach, Reads};
use crate::core::scan::{escaped, managed_files};

/// The lines about `member`.
pub fn of(app: &App, member: &Member, reach: &Reach) -> String {
    let opened = match member.agent {
        AgentKind::Claude => opened_to_claude(app),
        // What each is started with leaves no word to its settings.
        AgentKind::Codex | AgentKind::Antigravity => Vec::new(),
    };
    said(member, reach, &opened)
}

/// What the person's own settings, and those of the computer, open to a
/// Claude started here. The project's are left out of a room.
fn opened_to_claude(app: &App) -> Vec<String> {
    let config = run::config_of(app, None).ok().flatten();
    let profile = room_limits::profile_of(app, AgentKind::Claude);
    let mut files: Vec<PathBuf> = managed_files().settings;
    files.extend(own_settings(profile, config.as_ref()));
    let files: Vec<PathBuf> = files.into_iter().flat_map(files_at).collect();
    open_to_tools(&files, config.as_ref())
}

/// The person's settings Claude is started with: the profile's and, where it
/// has a base, that one's. Around a confined one envai takes out of the base's
/// what opens.
fn own_settings(profile: Option<PathBuf>, config: Option<&NestConfig>) -> Vec<PathBuf> {
    let base = config.filter(|config| !config.confine);
    let base = base.and_then(|config| config.base.clone());
    let dirs = profile.into_iter().chain(base);
    dirs.map(|dir| dir.join(SETTINGS)).collect()
}

const SETTINGS: &str = "settings.json";

/// The settings files at `path`: itself, or where it is a folder of them,
/// those in it.
fn files_at(path: PathBuf) -> Vec<PathBuf> {
    let Ok(inside) = fs::read_dir(&path) else {
        return vec![path];
    };
    let inside = inside.flatten().map(|item| item.path());
    let mut files: Vec<PathBuf> = inside
        .filter(|file| file.extension().is_some_and(|ending| ending == "json"))
        .collect();
    files.sort();
    files
}

fn said(member: &Member, reach: &Reach, opened: &[String]) -> String {
    let guest = guests::of(member.agent);
    let tilde = |path: &Path| tilde(path, &reach.home);
    let reads = match guest.reads(reach) {
        Reads::Within(dir) if !opened.is_empty() => {
            format!("{} and more: {}", tilde(&dir), escaped(&opened.join(", ")))
        }
        Reads::Within(dir) => format!("only {}", tilde(&dir)),
        Reads::WithinAtHome(dir) => format!("only {} of your home", tilde(&dir)),
        Reads::Anything => "any file you can".into(),
    };
    let mut said = format!(
        "{} can read {reads}; what it reads goes to {}",
        member.name,
        guest.provider()
    );
    for file in guest.starts(reach) {
        let file = tilde(&file);
        said += &format!(
            "\n{} may start what {file} names, which nothing here holds",
            member.name
        );
    }
    said
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(agent: AgentKind, reach: &Reach, opened: &[&str]) -> String {
        let name = "M".into();
        let opened: Vec<String> = opened.iter().map(|&why| why.into()).collect();
        said(&Member { name, agent }, reach, &opened)
    }

    fn reach(home: &Path) -> Reach {
        Reach {
            folder: home.join("p/sub"),
            project: home.join("p"),
            home: home.into(),
            shut: Vec::new(),
        }
    }

    #[test]
    fn what_a_member_reads_is_told_in_one_line() {
        let reach = reach(Path::new("/h"));
        let told = |agent| told(agent, &reach, &[]);
        assert_eq!(
            told(AgentKind::Claude),
            "M can read only ~/p/sub; what it reads goes to Anthropic"
        );
        assert_eq!(
            told(AgentKind::Codex),
            "M can read only ~/p of your home; what it reads goes to OpenAI"
        );
        assert_eq!(
            told(AgentKind::Antigravity),
            "M can read any file you can; what it reads goes to Google"
        );
    }

    #[test]
    fn only_is_not_said_where_more_is_open() {
        let opened = ["a sets b", "c\u{1b} allows d"];
        let told = told(AgentKind::Claude, &reach(Path::new("/h")), &opened);
        assert!(
            told.starts_with("M can read ~/p/sub and more: a sets b, c"),
            "{told}"
        );
        assert!(
            told.ends_with(" allows d; what it reads goes to Anthropic"),
            "{told}"
        );
        assert!(!told.contains('\u{1b}'));
    }

    #[test]
    fn the_settings_of_a_base_count_where_no_wall_takes_out_what_they_open() {
        let config = NestConfig {
            base: Some("/b".into()),
            ..NestConfig::default()
        };
        let own = |config| own_settings(Some("/p".into()), config);
        let of = |dir: &str| Path::new(dir).join(SETTINGS);
        assert_eq!(own(Some(&config)), [of("/p"), of("/b")]);
        let walled = NestConfig {
            confine: true,
            ..config.clone()
        };
        assert_eq!(own(Some(&walled)), [of("/p")]);
        assert_eq!(own(None), [of("/p")]);
        assert!(own_settings(None, None).is_empty());
    }

    #[test]
    fn a_folder_of_settings_stands_for_the_files_in_it() {
        let dir = tempfile::tempdir().unwrap();
        let at = |name: &str| dir.path().join(name);
        for name in ["b.json", "a.json", "a.txt"] {
            fs::write(at(name), "{}").unwrap();
        }
        assert_eq!(files_at(dir.path().into()), [at("a.json"), at("b.json")]);
        assert_eq!(files_at(at("a.json")), [at("a.json")]);
        assert_eq!(files_at(at("none")), [at("none")]);
    }

    #[test]
    fn hooks_that_nothing_holds_are_named() {
        let dir = tempfile::tempdir().unwrap();
        let hooks = dir.path().join("p/.agents/hooks.json");
        fs::create_dir_all(hooks.parent().unwrap()).unwrap();
        fs::write(hooks, "{}").unwrap();
        let reach = reach(dir.path());
        let told = |agent| told(agent, &reach, &[]);
        let hooks = "\nM may start what ~/p/.agents/hooks.json names, which nothing here holds";
        assert!(told(AgentKind::Antigravity).ends_with(hooks));
        assert!(!told(AgentKind::Codex).contains("hooks"));
    }
}
