//! The harness of the `envai codeglance` tests: a home of its own, agents
//! that only write down what they were told, and a fake codeglance.

use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use envai::core::codeglance::instructions;
use envai::core::nest::Nest;
use envai::core::registry::RegistryStore;
use envai::core::skill::install;

use super::World;

/// What each outside agent and the usual Claude were told, and with which
/// profile; a file `refuse` makes them fail.
pub const FAKE_AGENT: &str = r#"#!/bin/sh
name="$(basename "$0")"
echo "$name|${CODEX_HOME-}${CLAUDE_CONFIG_DIR-}|$*" >> "$HOME/calls"
if [ -f "$HOME/refuse" ]; then echo "no, not now" >&2; exit 3; fi
"#;

/// The Claude installed into a profile, as envai starts it.
pub const INSTALLED_CLAUDE: &str = r#"#!/bin/sh
shift 2
echo "installed|$CLAUDE_CONFIG_DIR|$*" >> "$CLAUDE_CONFIG_DIR/../calls"
case "$*" in
  *"mcp add "*) echo '{"mcpServers": {"github": {}, "codeglance": {}}}' > "$CLAUDE_CONFIG_DIR/.claude.json" ;;
  *"mcp remove "*) echo '{"mcpServers": {"github": {}}}' > "$CLAUDE_CONFIG_DIR/.claude.json" ;;
esac
"#;

/// The skill the fake codeglance prints for `codeglance skill`.
pub const FAKE_SKILL: &str = "---\nname: codeglance\ndescription: the fake's\n---\n# fake\n";
/// envai's own skill, as the program carries it.
pub const ENVAI_SKILL: &str = include_str!("../../skills/envai/SKILL.md");

pub const FAKE_CODEGLANCE: &str = r#"#!/bin/sh
case "$*" in
  "skill") printf -- '---\nname: codeglance\ndescription: the fake'"'"'s\n---\n# fake\n' ;;
  "agy-allow --board --server codeglance") printf '["mcp(codeglance/board)","mcp(codeglance/claim)","mcp(codeglance/find_symbol)"]\n' ;;
  "board --as envai") if [ -d .git ]; then printf 'You are envai on this board.\nNothing new on the board.\n'; else echo "codeglance: not in a repository" >&2; exit 1; fi ;;
esac
"#;

pub struct Cli {
    pub world: World,
}

impl Cli {
    pub fn new() -> Self {
        let world = World::new();
        for agent in ["codex", "agy", "claude"] {
            let file = world.write(&format!("usual/{agent}"), FAKE_AGENT);
            fs::set_permissions(file, fs::Permissions::from_mode(0o755)).unwrap();
        }
        world.write(".codex-work/config.toml", "");
        world.write(".gemini/antigravity-cli/settings.json", "{}");
        world.write(".claude.json", "{}");
        fs::create_dir_all(world.home.join(".claude")).unwrap();
        Self { world }
    }

    /// codeglance where cargo puts it.
    pub fn installed(&self) -> PathBuf {
        self.installed_as(FAKE_CODEGLANCE)
    }

    /// A codeglance of another make where cargo puts it.
    pub fn installed_as(&self, script: &str) -> PathBuf {
        let file = self.world.write(".cargo/bin/codeglance", script);
        fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
        file
    }

    /// Both skills as `on` leaves them, in the skills folder at `dir`.
    pub fn skilled(&self, dir: &str) {
        let root = self.world.home.join(dir);
        install(&root, "envai", ENVAI_SKILL);
        install(&root, "codeglance", FAKE_SKILL);
    }

    /// A profile made by `envai add`, with a Claude of its own.
    pub fn made(&self, name: &str) -> PathBuf {
        self.made_as(name, INSTALLED_CLAUDE)
    }

    /// The same with a Claude of another make.
    pub fn made_as(&self, name: &str, script: &str) -> PathBuf {
        let home = self.world.paths.profiles_dir().join(name).join("home");
        fs::create_dir_all(&home).unwrap();
        let nest = Nest::on_profile(&self.world.home, &home, &self.world.paths);
        nest.create().unwrap();
        let mut record = self.world.install(&nest, script);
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

    pub fn command(&self, args: &[&str]) -> Command {
        let mut command = self.envai(&["codeglance"]);
        command.args(args);
        command
    }

    /// envai with `args`, in the folder, as nobody but this home.
    pub fn envai(&self, args: &[&str]) -> Command {
        let home = self.world.home.to_str().unwrap();
        let mut command = Command::new(env!("CARGO_BIN_EXE_envai"));
        command
            .args(args)
            .current_dir(self.world.root())
            .env_clear()
            .env("PATH", format!("{home}/usual:/usr/bin:/bin"))
            .env("HOME", home)
            .stdin(Stdio::null());
        command
    }

    pub fn ok(&self, args: &[&str]) -> String {
        let (good, said) = said(&self.command(args).output().unwrap());
        assert!(good, "{args:?}: {said}");
        said
    }

    pub fn fails(&self, args: &[&str]) -> String {
        let (good, said) = said(&self.command(args).output().unwrap());
        assert!(!good, "{args:?}: {said}");
        said
    }

    /// What the agents were told, one line each, the home written as `~`.
    pub fn calls(&self, at: &Path) -> Vec<String> {
        let text = fs::read_to_string(at.join("calls")).unwrap_or_default();
        let _ = fs::remove_file(at.join("calls"));
        let home = self.world.home.to_string_lossy().into_owned();
        text.lines().map(|line| line.replace(&home, "~")).collect()
    }

    /// envai's lines in the instructions file at `path`, as `on` writes them.
    pub fn instructed(&self, path: &str) {
        let block = instructions::MARKERS.with("", instructions::TEXT).unwrap();
        self.world.write(path, &block);
    }

    pub fn file(&self, path: &str) -> String {
        fs::read_to_string(self.world.home.join(path)).unwrap_or_default()
    }
}

pub fn said(output: &Output) -> (bool, String) {
    let said = [&output.stdout[..], &output.stderr].concat();
    (
        output.status.success(),
        String::from_utf8_lossy(&said).into_owned(),
    )
}

/// `script` run, with `keys` typed once it asks.
pub fn typed(script: &mut Command, keys: &str) -> (bool, String) {
    let mut child = script
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(1500));
    let _ = stdin.write_all(keys.as_bytes());
    drop(stdin);
    said(&child.wait_with_output().unwrap())
}
