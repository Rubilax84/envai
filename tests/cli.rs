//! The built program itself, on a home folder of its own, with a shell
//! script in place of Claude.
mod support;

use std::fs;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use claude_nest::core::nest::Nest;
use claude_nest::core::registry::{Record, RegistryStore};
use serde_json::Value;
use support::*;

const CLAUDE: &str = r#"#!/bin/sh
shift 2
echo "$*" >> "$CLAUDE_CONFIG_DIR/calls"
case "$*" in
  "auth status --json") echo '{"loggedIn":true,"email":"me@example.com"}' ;;
  "auth logout") [ ! -f "$CLAUDE_CONFIG_DIR/stuck" ] ;;
  fail) exit 7 ;;
  *) echo "claude ran: $*" ;;
esac
"#;

struct Cli {
    world: World,
    nest: Nest,
}

impl Cli {
    fn new() -> Self {
        let world = World::new();
        fs::create_dir_all(world.home.join(".Trash")).unwrap();
        let (nest, mut record) = world.installed(CLAUDE);
        record.config.channel = "2.1.330".parse().unwrap();
        let cli = Self { world, nest };
        cli.store()
            .update(|r| Ok(r.nests.insert(cli.nest.root().into(), record)))
            .unwrap();
        cli
    }

    fn store(&self) -> RegistryStore {
        RegistryStore::new(self.world.paths.registry_file())
    }

    fn record(&self) -> Option<Record> {
        self.store().load().unwrap().nests.remove(self.nest.root())
    }

    fn at(&self, cwd: &Path, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_claude-nest"))
            .args(args)
            .current_dir(cwd)
            .env_clear()
            .envs([
                ("PATH", "/usr/bin:/bin"),
                ("SHELL", "/bin/zsh"),
                ("HOME", self.world.home.to_str().unwrap()),
            ])
            .env("HTTPS_PROXY", "http://127.0.0.1:9")
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }

    fn ok(&self, args: &[&str]) -> String {
        let output = self.at(self.nest.root(), args);
        assert!(
            output.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap()
    }

    fn fails(&self, args: &[&str]) -> String {
        let output = self.at(self.nest.root(), args);
        assert!(!output.status.success(), "{args:?}");
        String::from_utf8(output.stderr).unwrap()
    }

    fn calls(&self) -> String {
        fs::read_to_string(self.nest.profile().join("calls")).unwrap_or_default()
    }
}

#[test]
fn run_is_claude_itself() {
    let cli = Cli::new();
    assert_eq!(cli.ok(&["run", "--", "-p", "hi"]), "claude ran: -p hi\n");
    assert_eq!(
        cli.ok(&["run", "-p", "--model", "x"]),
        "claude ran: -p --model x\n"
    );
    assert_eq!(cli.ok(&["run"]), "claude ran: \n");
    assert_eq!(
        cli.at(cli.nest.root(), &["run", "--", "fail"])
            .status
            .code(),
        Some(7)
    );
}

#[test]
fn outside_the_folder_there_is_nothing_to_run() {
    let cli = Cli::new();
    for args in [
        &["run"][..],
        &["login"],
        &["status"],
        &["config"],
        &["update"],
        &["doctor"],
        &["remove", "--yes"],
        &["which"],
    ] {
        let output = cli.at(&cli.world.home, args);
        assert!(!output.status.success(), "{args:?}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains("claude-nest init"),
            "{args:?}"
        );
    }
    assert_eq!(cli.calls(), "");
    let quiet = cli.at(&cli.world.home, &["which", "--quiet"]);
    assert_eq!(
        (quiet.status.code(), quiet.stdout.len(), quiet.stderr.len()),
        (Some(1), 0, 0)
    );
}

#[test]
fn above_the_folder_every_command_points_down_to_it() {
    let cli = Cli::new();
    for args in [&["login"][..], &["run"], &["status"], &["which"]] {
        let output = cli.at(&cli.world.home.join("work"), args);
        assert!(!output.status.success());
        let said = String::from_utf8(output.stderr).unwrap();
        assert!(said.contains("    cd ~/work/app\n"), "{args:?}: {said}");
    }
    let aside = cli.world.home.join("aside");
    fs::create_dir(&aside).unwrap();
    let said = String::from_utf8(cli.at(&aside, &["login"]).stderr).unwrap();
    assert!(
        !said.contains("cd ") && said.contains("claude-nest init"),
        "{said}"
    );
    assert_eq!(cli.calls(), "", "nothing ran");
}

#[test]
fn which_names_the_folder() {
    let cli = Cli::new();
    assert_eq!(
        cli.ok(&["which"]),
        format!("{}\n", cli.nest.root().display())
    );
    assert_eq!(cli.ok(&["which", "--quiet"]), "");
}

#[test]
fn a_planted_nest_never_runs() {
    let cli = Cli::new();
    let cloned = cli.world.home.join("work/cloned");
    let planted = cloned.join(".claude-nest/bin");
    fs::create_dir_all(&planted).unwrap();
    fs::copy(cli.nest.binary(), planted.join("claude")).unwrap();
    let output = cli.at(&cloned, &["run"]);
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
}

#[test]
fn a_moved_stamp_is_remembered() {
    let cli = Cli::new();
    let before = cli.record().unwrap().installed.unwrap();
    fs::copy(cli.nest.binary(), cli.nest.dir().join("b")).unwrap();
    fs::rename(cli.nest.dir().join("b"), cli.nest.binary()).unwrap();
    cli.ok(&["run"]);
    let after = cli.record().unwrap().installed.unwrap();
    assert_ne!(before.stamp, after.stamp);
    assert_eq!(before.sha256, after.sha256);
}

#[test]
fn status_and_list_speak_to_people_and_scripts() {
    let cli = Cli::new();
    let status = cli.ok(&["status"]);
    assert!(
        status.contains("~/work/app")
            && status.contains("me@example.com")
            && status.contains("2.1.330")
    );
    let json: Value = serde_json::from_str(&cli.ok(&["status", "--json"])).unwrap();
    assert_eq!(json["account"]["loggedIn"], true);
    assert!(cli.ok(&["list"]).contains("~/work/app"));
    let json: Value = serde_json::from_str(&cli.ok(&["list", "--json"])).unwrap();
    assert!(json[cli.nest.root().to_str().unwrap()]["installed"].is_object());
    assert!(
        cli.ok(&[]).contains("~/work/app"),
        "no terminal, no dashboard"
    );
}

#[test]
fn config_shows_changes_and_refuses() {
    let cli = Cli::new();
    cli.world.write("base/skills/one/SKILL.md", "x");
    cli.world.write("other/skills/two/SKILL.md", "x");
    assert!(cli.ok(&["config"]).contains("allow-read"));
    assert_eq!(cli.ok(&["config", "confine"]), "off\n");
    assert_eq!(cli.ok(&["config", "base", "~/base"]), "base is ~/base\n");
    cli.ok(&["run"]);
    let skills = cli.nest.profile().join("skills");
    assert!(skills.join("one").exists());
    cli.ok(&["config", "base", "~/other"]);
    assert!(
        !skills.join("one").is_symlink(),
        "the old base leaves at once"
    );
    cli.ok(&["run"]);
    assert!(skills.join("two").exists());
    cli.fails(&["config", "base", "~/gone"]);
    cli.fails(&["config", "nothing", "x"]);
    fs::create_dir_all(cli.world.home.join(".claude/shared")).unwrap();
    cli.fails(&["config", "base", "~/.claude/shared"]);
    assert_eq!(cli.ok(&["config", "base"]), "~/other\n");
    assert!(skills.join("two").exists());
    cli.ok(&["config", "base", "none"]);
    assert!(!skills.join("two").is_symlink());
}

#[test]
fn login_and_logout_reach_the_folders_claude() {
    let cli = Cli::new();
    let said = cli.ok(&["login"]);
    assert!(said.contains("Signed in as me@example.com"), "{said}");
    assert!(
        said.ends_with("Open a new terminal and type claude in ~/work/app\n"),
        "{said}"
    );
    let said = cli.ok(&["login"]);
    assert!(
        said.ends_with("Type claude in ~/work/app to start it\n"),
        "{said}"
    );
    cli.ok(&["logout"]);
    assert!(cli.calls().contains("auth login\n") && cli.calls().contains("auth logout\n"));
    fs::write(cli.nest.profile().join("stuck"), "").unwrap();
    assert!(cli.fails(&["logout"]).contains("did not sign out"));
}

#[test]
fn update_leaves_an_intact_pinned_version_alone() {
    let cli = Cli::new();
    assert!(cli.ok(&["update"]).contains("already"));
    assert!(
        cli.world.home.join(".zshrc").exists(),
        "typing claude works too"
    );
}

/// The proxy leads nowhere, so an attempt to download is a failure here.
#[test]
fn the_terminal_can_be_left_alone_and_zsh_can_live_elsewhere() {
    let cli = Cli::new();
    let with = |name, value: &str| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_claude-nest"));
        command
            .arg("update")
            .current_dir(cli.nest.root())
            .env_clear();
        command
            .env("HOME", &cli.world.home)
            .env("PATH", "/usr/bin:/bin");
        assert!(
            command
                .env("SHELL", "/bin/zsh")
                .env(name, value)
                .output()
                .unwrap()
                .status
                .success()
        );
    };
    with("CLAUDE_NEST_KEEP_SHELL", "1");
    assert!(!cli.world.home.join(".zshrc").exists());
    let away = cli.world.home.join("zsh");
    with("ZDOTDIR", away.to_str().unwrap());
    assert!(away.join(".zshrc").exists() && !cli.world.home.join(".zshrc").exists());
}

#[test]
fn update_replaces_a_damaged_one() {
    let cli = Cli::new();
    fs::write(cli.nest.binary(), "evil").unwrap();
    assert!(cli.fails(&["update"]).contains("cannot reach"));
}

#[test]
fn remove_asks_signs_out_and_trashes() {
    let cli = Cli::new();
    assert!(cli.fails(&["remove"]).contains("--yes"));
    assert!(cli.record().is_some() && cli.nest.binary().exists());
    let said = cli.ok(&["remove", "--yes"]);
    assert!(said.contains("~/.Trash/claude-nest app"), "{said}");
    assert!(!said.contains("Keychain"));
    assert!(cli.record().is_none() && !cli.nest.dir().exists());
    let trashed = cli.world.home.join(".Trash/claude-nest app/home/calls");
    assert!(fs::read_to_string(trashed).unwrap().contains("auth logout"));
}

#[test]
fn remove_says_when_the_login_may_have_stayed() {
    for damage in ["stuck", "replaced", "gone"] {
        let cli = Cli::new();
        match damage {
            "stuck" => fs::write(cli.nest.profile().join("stuck"), "").unwrap(),
            "replaced" => fs::write(cli.nest.binary(), "evil").unwrap(),
            _ => fs::remove_dir_all(cli.nest.dir()).unwrap(),
        }
        let said = cli.ok(&["remove", "--yes"]);
        assert!(said.contains("Keychain Access"), "{damage}: {said}");
        assert!(cli.record().is_none());
    }
}

#[test]
fn init_refuses_before_it_writes_anything() {
    let cli = Cli::new();
    let free = cli.world.home.join("work/free");
    fs::create_dir_all(&free).unwrap();
    for args in [
        &["init", "--yes", "--base", "~/gone"][..],
        &["init", "--yes", "--channel", "nightly"],
        &["init", "--yes", "/gone"],
        &["init", "--yes", "~"],
    ] {
        assert!(!cli.at(&free, args).status.success(), "{args:?}");
    }
    let home = cli.at(&cli.world.home, &["init", "--yes"]);
    assert!(String::from_utf8_lossy(&home.stderr).contains("whole home"));
    git(&free, &["init", "-q"]);
    fs::create_dir_all(free.join(".claude-nest")).unwrap();
    fs::write(free.join(".claude-nest/x"), "x").unwrap();
    git(&free, &["add", "-f", ".claude-nest/x"]);
    let planted = cli.at(&free, &["init", "--yes"]);
    assert!(
        String::from_utf8_lossy(&planted.stderr).contains("git rm"),
        "{planted:?}"
    );
    assert_eq!(cli.store().load().unwrap().nests.len(), 1);
}

#[test]
fn init_never_adopts_a_profile_that_came_with_the_folder() {
    let cli = Cli::new();
    let free = cli.world.home.join("work/free");
    let planted = free.join(".claude-nest/home/settings.json");
    fs::create_dir_all(planted.parent().unwrap()).unwrap();
    fs::write(&planted, "{}").unwrap();
    let output = cli.at(&free, &["init", "--yes"]);
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("did not make it"),
        "{output:?}"
    );
    fs::remove_dir_all(free.join(".claude-nest")).unwrap();
    std::os::unix::fs::symlink("/nowhere", free.join(".claude-nest")).unwrap();
    let output = cli.at(&free, &["init", "--yes"]);
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("did not make it"),
        "{output:?}"
    );
    assert_eq!(cli.store().load().unwrap().nests.len(), 1);
}

#[test]
fn init_again_changes_the_settings_and_keeps_the_rest() {
    let cli = Cli::new();
    cli.world.write("base/skills/one/SKILL.md", "x");
    cli.ok(&["config", "inherit", "on"]);
    let said = cli.ok(&["init", "--yes", "--base", "~/base", "--confine"]);
    assert!(said.contains("Open a new terminal"), "{said}");
    assert!(cli.world.home.join(".zshrc").exists());
    let config = cli.record().unwrap().config;
    assert!(config.inherit && config.confine);
    assert_eq!(config.base, Some(cli.world.home.join("base")));
    cli.ok(&["run"]);
    cli.world.write("other/x", "x");
    cli.ok(&["init", "--yes", "--base", "~/other"]);
    assert!(!cli.nest.profile().join("skills/one").is_symlink());
}

#[test]
fn doctor_fails_when_something_is_broken() {
    let cli = Cli::new();
    let output = cli.at(cli.nest.root(), &["doctor"]);
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("Signed by Anthropic"));
    assert!(String::from_utf8_lossy(&output.stderr).contains("1 check failed"));
}

#[test]
fn shell_prints_a_hook_or_says_which_it_knows() {
    let cli = Cli::new();
    for shell in ["zsh", "bash", "fish"] {
        assert!(
            cli.ok(&["shell", shell])
                .contains("claude-nest which --quiet")
        );
    }
    assert!(cli.fails(&["shell", "tcsh"]).contains("zsh, bash or fish"));
}
