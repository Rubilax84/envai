use std::fs;

use super::*;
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

    fn rows(&self) -> [Row; 4] {
        let managed = [self.dir.path().join("managed-settings.json")];
        rows(&Start {
            nest: &Nest::at(&self.root()),
            config: &self.config,
            cwd: &self.root().join("inner"),
            args: &self.args,
            managed: &managed,
        })
    }

    #[track_caller]
    fn is(&self, process: Process, status: Status, why: &str) {
        let rows = self.rows();
        let row = rows.iter().find(|row| row.process == process).unwrap();
        assert_eq!(row.status, status, "{row:?}");
        assert!(row.why.contains(why), "{row:?}");
        for other in rows.iter().filter(|row| row.process != process) {
            assert!(other.is_held(), "{other:?}");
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
fn hooks_and_an_agents_servers_are_off_only_in_a_wholly_strict_start() {
    let mut place = whole();
    for strict in [Strictness::Off, Strictness::On] {
        place.config.strict = strict;
        let [_, servers, hooks, _] = place.rows();
        assert_eq!(servers.status, Status::Loose, "{servers:?}");
        assert!(servers.why.contains("an agent"), "{servers:?}");
        assert_eq!(hooks.status, Status::Loose, "{hooks:?}");
        assert!(hooks.why.contains("strict whole"), "{hooks:?}");
    }
    place.config.strict = Strictness::Whole;
    // An administrator's stay on, so what they are is asked.
    place.write(&place.dir.path().join("managed-settings.json"), "{}");
    place.is(Process::Hooks, Status::Unknown, "managed-settings.json");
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
            place.is(Process::Helpers, Status::Unknown, "cannot be read");
        }
    }
}

#[test]
fn the_bases_settings_and_those_of_a_flag_count_too() {
    let mut place = whole();
    let base = place.dir.path().join("base");
    place.write(&base.join(SETTINGS), r#"{"awsAuthRefresh": "x"}"#);
    place.config.base = Some(base);
    place.is(Process::Helpers, Status::Loose, "awsAuthRefresh");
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
