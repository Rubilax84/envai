use std::fs;
use std::path::Path;

use super::*;
use crate::core::confine::of_project;
use crate::core::strictness::Strictness;

struct Place {
    dir: tempfile::TempDir,
    config: NestConfig,
    args: Vec<OsString>,
}

/// With nothing outside the walls.
fn whole() -> Place {
    let config = NestConfig {
        confine: true,
        strict: Strictness::Whole,
        allow_mcp: Some(Vec::new()),
        ..NestConfig::default()
    };
    Place {
        dir: tempfile::tempdir().unwrap(),
        config,
        args: Vec::new(),
    }
}

impl Place {
    fn root(&self) -> PathBuf {
        self.dir.path().canonicalize().unwrap().join("app")
    }

    fn write(&self, file: &Path, text: &str) {
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }

    /// Nothing of an administrator's is there until it is written.
    fn managed(&self) -> Managed {
        let at = |name| self.dir.path().join(name);
        Managed {
            settings: vec![at("managed-settings.json"), at("managed-settings.d")],
            servers: at("managed-mcp.json"),
        }
    }

    fn rows(&self) -> [Row; 4] {
        let nest = Nest::at(&self.root());
        rows(&Start {
            nest: &nest,
            config: &self.config,
            project: &of_project(&nest, &self.root().join("inner")),
            args: &self.args,
            managed: &self.managed(),
        })
    }

    /// That one row is so, and every other is held.
    #[track_caller]
    fn is(&self, process: Process, status: Status, why: &str) {
        self.are(&[process], status, why);
    }

    #[track_caller]
    fn are(&self, processes: &[Process], status: Status, why: &str) {
        for row in self.rows() {
            if !processes.contains(&row.process) {
                assert!(row.is_held(), "{row:?}");
                continue;
            }
            assert_eq!(row.status, status, "{row:?}");
            assert!(row.why.contains(why), "{row:?}");
        }
    }
}

#[test]
fn nothing_is_outside_where_all_is_shut() {
    let rows = whole().rows();
    assert!(rows.iter().all(Row::is_held), "{rows:?}");
    let statuses = rows.map(|row| row.status);
    assert_eq!(
        statuses,
        [Status::Walled, Status::Off, Status::Off, Status::Off]
    );
}

#[test]
fn commands_are_held_by_either_wall() {
    let mut place = whole();
    place.config.confine = false;
    place.is(Process::Commands, Status::Loose, "sandbox-commands");
    place.config.sandbox_commands = true;
    assert!(place.rows().iter().all(Row::is_held));
}

#[test]
fn a_server_is_outside_wherever_one_may_be() {
    let mut place = whole();
    place.config.allow_mcp = None;
    place.is(Process::Servers, Status::Loose, "any");
    place.config.allow_mcp = Some(vec!["docs".into()]);
    place.is(Process::Servers, Status::Loose, "docs");
    place.config.allow_mcp = Some(Vec::new());
    for flag in ["--chrome", "--mcp-config=a.json", "--mcp-config"] {
        place.args = vec![flag.into()];
        place.is(Process::Servers, Status::Loose, "may bring one");
    }
    place.args = vec!["--no-chrome".into(), "--mcp-configs".into()];
    assert!(place.rows().iter().all(Row::is_held));
    place.args = Vec::new();
    let settings = place.root().join(".claude/settings.json");
    let lets = r#"{"allowedMcpServers": [{"serverName": "x"}]}"#;
    place.write(&settings, lets);
    place.is(Process::Servers, Status::Loose, "allowedMcpServers in ");
    place.write(&settings, r#"{"allowedMcpServers": []}"#);
    assert!(place.rows().iter().all(Row::is_held));
}

#[test]
fn hooks_are_off_only_in_a_wholly_strict_start() {
    let mut place = whole();
    for strict in [Strictness::Off, Strictness::On] {
        place.config.strict = strict;
        place.is(Process::Hooks, Status::Loose, "strict whole");
    }
    place.config.strict = Strictness::Whole;
}

#[test]
fn what_an_administrator_sets_is_not_known_to_be_off() {
    // Settings may hold hooks and name servers, whatever a profile says.
    let both = [Process::Servers, Process::Hooks];
    let place = whole();
    let file = &place.managed().settings[0];
    place.write(file, "{}");
    place.are(&both, Status::Unknown, "managed-settings.json may");
    let place = whole();
    fs::create_dir(&place.managed().settings[1]).unwrap();
    place.are(&both, Status::Unknown, "managed-settings.d may");
    // The servers' own file holds no hooks.
    let mut place = whole();
    place.write(&place.managed().servers, "{}");
    place.is(Process::Servers, Status::Unknown, "managed-mcp.json may");
    place.config.allow_mcp = None;
    place.is(Process::Servers, Status::Loose, "allow-mcp is any");
}

#[test]
fn programs_the_settings_name_are_told_without_what_they_say() {
    let of_profile = |place: &Place| Nest::at(&place.root()).profile().join(SETTINGS);
    let of_project = |place: &Place| place.root().join("inner/.claude/settings.local.json");
    let files: [&dyn Fn(&Place) -> PathBuf; 2] = [&of_profile, &of_project];
    for file in files {
        let place = whole();
        place.write(&file(&place), r#"{"apiKeyHelper": "echo hunter2"}"#);
        place.is(Process::Helpers, Status::Loose, "apiKeyHelper in ");
        assert!(place.rows().iter().all(|row| !row.why.contains("hunter2")));
        place.write(&file(&place), r#"{"enabledPlugins": {"a@b": true}}"#);
        place.is(Process::Helpers, Status::Loose, "enabledPlugins");
        for harmless in [
            r#"{"apiKeyHelper": "", "awsAuthRefresh": null}"#,
            r#"{"enabledPlugins": {"a@b": false}}"#,
            r#"{"statusLine": {"type": "command", "command": "x"}}"#,
            "",
        ] {
            place.write(&file(&place), harmless);
            assert!(place.rows().iter().all(Row::is_held), "{harmless}");
        }
        for broken in ["{", "[]"] {
            place.write(&file(&place), broken);
            // What it lets of the servers is not known either.
            let both = [Process::Servers, Process::Helpers];
            place.are(&both, Status::Unknown, "cannot be read");
        }
    }
}

#[test]
fn the_bases_settings_and_those_of_a_flag_count_too() {
    let mut place = whole();
    let base = place.dir.path().join("base");
    place.write(&base.join(SETTINGS), r#"{"awsAuthRefresh": "x"}"#);
    place.config.base = Some(base.clone());
    place.is(Process::Helpers, Status::Loose, "awsAuthRefresh");
    // envai puts its own list of servers in place of the base's.
    let lets = r#"{"allowedMcpServers": [{"serverName": "x"}]}"#;
    place.write(&base.join(SETTINGS), lets);
    assert!(place.rows().iter().all(Row::is_held));
    place.config.base = None;
    for flag in [
        "--settings",
        "--settings={}",
        "--plugin-dir",
        "--plugin-url",
    ] {
        place.args = vec![flag.into()];
        place.is(Process::Helpers, Status::Unknown, "may name some");
    }
    // Those the settings of the profile add count as those typed.
    place.args = Vec::new();
    place.config.args = vec!["--plugin-dir".into(), "/x".into()];
    place.is(Process::Helpers, Status::Unknown, "--plugin-dir");
}
