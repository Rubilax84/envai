//! `envai codeglance`, run as a person runs it, with agents that only write
//! down what they were told.

mod support;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use envai::core::codeglance;
use envai::core::nest::Nest;
use envai::core::registry::RegistryStore;
use serde_json::Value;
use support::*;

/// What each outside agent and the usual Claude were told, and with which
/// profile; a file `refuse` makes them fail.
const FAKE_AGENT: &str = r#"#!/bin/sh
name="$(basename "$0")"
echo "$name|${CODEX_HOME-}${GEMINI_CLI_HOME-}${CLAUDE_CONFIG_DIR-}|$*" >> "$HOME/calls"
if [ -f "$HOME/refuse" ]; then echo "no, not now" >&2; exit 3; fi
"#;

/// The Claude installed into a profile, as envai starts it.
const INSTALLED_CLAUDE: &str = r#"#!/bin/sh
shift 2
echo "installed|$CLAUDE_CONFIG_DIR|$*" >> "$CLAUDE_CONFIG_DIR/../calls"
case "$*" in
  *"mcp add "*) echo '{"mcpServers": {"github": {}, "codeglance": {}}}' > "$CLAUDE_CONFIG_DIR/.claude.json" ;;
  *"mcp remove "*) echo '{"mcpServers": {"github": {}}}' > "$CLAUDE_CONFIG_DIR/.claude.json" ;;
esac
"#;

const FAKE_CODEGLANCE: &str = r#"#!/bin/sh
case "$*" in
  "board --as envai") if [ -d .git ]; then printf 'You are envai on this board.\nNothing new on the board.\n'; else echo "codeglance: not in a repository" >&2; exit 1; fi ;;
esac
"#;

struct Cli {
    world: World,
}

impl Cli {
    fn new() -> Self {
        let world = World::new();
        for agent in ["codex", "gemini", "claude"] {
            let file = world.write(&format!("usual/{agent}"), FAKE_AGENT);
            fs::set_permissions(file, fs::Permissions::from_mode(0o755)).unwrap();
        }
        world.write(".codex-work/config.toml", "");
        world.write(".gemini-work/.gemini/settings.json", "{}");
        world.write(".claude.json", "{}");
        fs::create_dir_all(world.home.join(".claude")).unwrap();
        Self { world }
    }

    /// codeglance where cargo puts it.
    fn installed(&self) -> PathBuf {
        let file = self.world.write(".cargo/bin/codeglance", FAKE_CODEGLANCE);
        fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
        file
    }

    /// A profile made by `envai add`, with a Claude of its own.
    fn made(&self, name: &str) -> PathBuf {
        let home = self.world.paths.profiles_dir().join(name).join("home");
        fs::create_dir_all(&home).unwrap();
        let nest = Nest::on_profile(&self.world.home, &home, &self.world.paths);
        nest.create().unwrap();
        let mut record = self.world.install(&nest, INSTALLED_CLAUDE);
        record.config.channel = "2.1.330".parse().unwrap();
        let store = RegistryStore::new(self.world.paths.registry_file());
        store
            .update(|registry| {
                registry.profiles.insert(home.clone(), record);
                registry.names.insert(home.clone(), name.into());
                Ok(())
            })
            .unwrap();
        home
    }

    fn command(&self, args: &[&str]) -> Command {
        let home = self.world.home.to_str().unwrap();
        let mut command = Command::new(env!("CARGO_BIN_EXE_envai"));
        command
            .arg("codeglance")
            .args(args)
            .current_dir(self.world.root())
            .env_clear()
            .env("PATH", format!("{home}/usual:/usr/bin:/bin"))
            .env("HOME", home)
            .stdin(Stdio::null());
        command
    }

    fn ok(&self, args: &[&str]) -> String {
        let (good, said) = said(&self.command(args).output().unwrap());
        assert!(good, "{args:?}: {said}");
        said
    }

    fn fails(&self, args: &[&str]) -> String {
        let (good, said) = said(&self.command(args).output().unwrap());
        assert!(!good, "{args:?}: {said}");
        said
    }

    /// What the agents were told, one line each, the home written as `~`.
    fn calls(&self, at: &Path) -> Vec<String> {
        let text = fs::read_to_string(at.join("calls")).unwrap_or_default();
        let _ = fs::remove_file(at.join("calls"));
        let home = self.world.home.to_string_lossy().into_owned();
        text.lines().map(|line| line.replace(&home, "~")).collect()
    }

    fn file(&self, path: &str) -> String {
        fs::read_to_string(self.world.home.join(path)).unwrap_or_default()
    }
}

fn said(output: &Output) -> (bool, String) {
    let said = [&output.stdout[..], &output.stderr].concat();
    (output.status.success(), String::from_utf8(said).unwrap())
}

#[test]
fn the_list_says_where_it_is_and_which_profiles_have_it() {
    let cli = Cli::new();
    let listed = cli.ok(&[]);
    assert!(
        listed.starts_with(
            "codeglance is not installed. Install it with: cargo install --locked codeglance"
        ),
        "{listed}"
    );
    assert!(listed.contains("\n  codex-work  off"), "{listed}");
    let program = cli.installed();
    cli.world.write(
        ".codex-work/config.toml",
        "[mcp_servers.codeglance]\ncommand = \"x\"\n",
    );
    let listed = cli.ok(&[]);
    let first = listed.lines().next().unwrap();
    assert_eq!(first, format!("codeglance {}", program.display()));
    let codex = listed.lines().filter(|line| line.ends_with("  on"));
    assert_eq!(codex.count(), 1, "{listed}");
}

#[test]
fn an_outside_agent_is_told_by_its_own_command_and_only_when_needed() {
    let cli = Cli::new();
    let home = cli.world.home.clone();
    let off = cli.ok(&["off", "codex-work"]);
    assert_eq!(
        off.trim(),
        "codeglance is off for codex-work",
        "off needs no program"
    );
    assert_eq!(
        cli.calls(&home),
        Vec::<String>::new(),
        "it had nothing to take away"
    );
    let refused = cli.fails(&["on", "codex-work"]);
    assert!(refused.contains("codeglance is not installed"), "{refused}");
    let program = cli.installed();
    let program = program
        .to_string_lossy()
        .replace(&*home.to_string_lossy(), "~");
    let on = cli.ok(&["on", "codex-work"]);
    assert_eq!(
        on.trim(),
        "codeglance is on for codex-work: from its next start"
    );
    assert_eq!(
        cli.calls(&home),
        [format!(
            "codex|~/.codex-work|mcp add codeglance -- {program} serve"
        )]
    );
    cli.world
        .write(".codex-work/config.toml", "[mcp_servers.codeglance]\n");
    cli.ok(&["on", "codex-work"]);
    assert_eq!(cli.calls(&home), Vec::<String>::new(), "already on");
    cli.ok(&["off", "codex-work"]);
    assert_eq!(
        cli.calls(&home),
        ["codex|~/.codex-work|mcp remove codeglance"]
    );

    cli.ok(&["on", "gemini-work"]);
    assert_eq!(
        cli.calls(&home),
        [format!(
            "gemini|~/.gemini-work|mcp add --scope user codeglance {program} serve"
        )]
    );
    cli.world.write(".codex-work/config.toml", "");
    fs::remove_file(home.join("usual/codex")).unwrap();
    let lacking = cli.fails(&["on", "codex-work"]);
    assert!(
        lacking.contains("Codex is not installed. Install it with: npm install -g @openai/codex"),
        "{lacking}"
    );
    assert_eq!(cli.calls(&home), Vec::<String>::new());
    fs::write(home.join("refuse"), "").unwrap();
    let failed = cli.fails(&["on", "gemini-work"]);
    assert!(failed.contains("said: no, not now"), "{failed}");
    assert!(!cli.file(".gemini-work/settings.json").contains("hooks"));
}

#[test]
fn claude_gets_its_server_and_its_hook_and_loses_both() {
    let cli = Cli::new();
    let home = cli.world.home.clone();
    let program = cli.installed();
    let tilde = |text: &str| text.replace(&*home.to_string_lossy(), "~");
    let short = tilde(&program.to_string_lossy());

    let usual = cli.ok(&["on", "main"]);
    assert!(usual.contains("codeglance is on for main"), "{usual}");
    assert_eq!(
        cli.calls(&home),
        [format!(
            "claude||mcp add --scope user codeglance -- {short} serve"
        )],
        "the usual Claude, without a profile named"
    );
    let settings: Value = serde_json::from_str(&cli.file(".claude/settings.json")).unwrap();
    let hook = &settings["hooks"]["SessionStart"][0]["hooks"][0]["command"];
    assert_eq!(
        hook.as_str().unwrap(),
        format!("{} hook", program.display())
    );

    let made = cli.made("work");
    let theirs = r#"{"model": "opus", "hooks": {"Stop": [{"hooks": [{"type": "command", "command": "ding"}]}]}}"#;
    fs::write(made.join("settings.json"), theirs).unwrap();
    cli.ok(&["on", "work"]);
    let told = cli.calls(made.parent().unwrap());
    let added = format!("mcp add --scope user codeglance -- {short} serve");
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(
        told[0].starts_with("installed|") && told[0].ends_with(&added),
        "{told:?}"
    );
    let settings = fs::read_to_string(made.join("settings.json")).unwrap();
    assert!(
        settings.contains("codeglance hook") && settings.contains("\"ding\""),
        "{settings}"
    );
    assert!(settings.contains("\"model\": \"opus\""), "{settings}");

    fs::write(
        made.join(".claude.json"),
        r#"{"mcpServers": {"codeglance": {}}}"#,
    )
    .unwrap();
    let off = cli.ok(&["off", "work"]);
    assert_eq!(off.trim(), "codeglance is off for work");
    let told = cli.calls(made.parent().unwrap());
    assert!(
        told[0].ends_with(" mcp remove --scope user codeglance"),
        "{told:?}"
    );
    let settings = fs::read_to_string(made.join("settings.json")).unwrap();
    assert!(!settings.contains("codeglance"), "{settings}");
    assert!(settings.contains("\"ding\""), "{settings}");
}

#[test]
fn a_linked_settings_file_is_written_where_it_points() {
    let cli = Cli::new();
    cli.installed();
    let real = cli.world.write("dotfiles/claude.json", "{}");
    std::os::unix::fs::symlink(&real, cli.world.home.join(".claude/settings.json")).unwrap();
    cli.ok(&["on", "main"]);
    assert!(
        fs::read_to_string(&real)
            .unwrap()
            .contains("codeglance hook")
    );
    let link = cli.world.home.join(".claude/settings.json");
    assert!(
        link.symlink_metadata().unwrap().file_type().is_symlink(),
        "still a link"
    );
}

#[test]
fn a_confined_claude_is_allowed_the_server_while_it_has_it() {
    let cli = Cli::new();
    cli.installed();
    let made = cli.made("work");
    let store = RegistryStore::new(cli.world.paths.registry_file());
    let allowed = |names: Option<Vec<&str>>| {
        store
            .update(|registry| {
                let record = registry.profiles.get_mut(&made).unwrap();
                record.config.allow_mcp = names.map(|n| n.into_iter().map(Into::into).collect());
                Ok(())
            })
            .unwrap();
    };
    let names = || {
        let registry = store.load().unwrap();
        registry.profiles[&made].config.allow_mcp.clone()
    };
    fs::write(
        made.join(".claude.json"),
        r#"{"mcpServers": {"github": {}}}"#,
    )
    .unwrap();
    allowed(Some(vec!["github"]));
    let on = cli.ok(&["on", "work"]);
    assert!(
        on.contains("and the MCP servers it may take name it"),
        "{on}"
    );
    assert_eq!(names(), Some(vec!["codeglance".into(), "github".into()]));
    let again = cli.ok(&["on", "work"]);
    assert!(!again.contains("may take"), "{again}");
    let off = cli.ok(&["off", "work"]);
    assert!(off.contains("no longer name it"), "{off}");
    assert_eq!(names(), Some(vec!["github".into()]));
    allowed(None);
    cli.ok(&["on", "work"]);
    assert_eq!(names(), None, "a Claude that takes any server is left so");
}

#[test]
fn a_managed_claude_without_its_own_install_is_not_mistaken_for_the_usual() {
    let cli = Cli::new();
    cli.installed();
    let made = cli.made("work");
    let store = RegistryStore::new(cli.world.paths.registry_file());
    store
        .update(|registry| {
            registry.profiles.get_mut(&made).unwrap().installed = None;
            Ok(())
        })
        .unwrap();
    let failed = cli.fails(&["on", "work"]);
    assert!(
        failed.contains("not installed into this folder"),
        "{failed}"
    );
    assert_eq!(
        cli.calls(&cli.world.home),
        Vec::<String>::new(),
        "the usual Claude untouched"
    );
}

#[test]
fn no_profile_named_means_the_one_that_starts_here() {
    let cli = Cli::new();
    cli.installed();
    let failed = cli.fails(&["on"]);
    assert!(
        failed.contains("nothing starts here: name the profile"),
        "{failed}"
    );
    let failed = cli.fails(&["on", "nobody"]);
    assert!(!failed.is_empty());
}

#[test]
fn the_board_is_what_codeglance_says_without_its_greeting() {
    let cli = Cli::new();
    let program = cli.installed();
    let repo = cli.world.root();
    let refused = codeglance::board(&program, &repo).unwrap_err().to_string();
    assert_eq!(refused, "not in a repository");
    fs::create_dir_all(repo.join(".git")).unwrap();
    assert_eq!(
        codeglance::board(&program, &repo).unwrap(),
        "Nothing new on the board."
    );
    let gone = codeglance::board(&cli.world.home.join("none"), &repo);
    assert!(
        gone.unwrap_err()
            .to_string()
            .contains("cannot ask codeglance")
    );
}
