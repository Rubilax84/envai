//! The built program itself, on a home folder of its own, with a shell
//! script in place of Claude.
mod support;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use envai::core::config::Key;
use envai::core::confine::passing;
use envai::core::direnv::allowance;
use envai::core::identity::store_name;
use envai::core::nest::Nest;
use envai::core::os::Os;
use envai::core::registry::{Record, Registry, RegistryStore};
use serde_json::Value;
use support::*;

const CLAUDE: &str = r#"#!/bin/sh
shift 2
echo "$*" >> "$CLAUDE_CONFIG_DIR/calls"
case "$*" in
  "auth status --json") if [ -f "$CLAUDE_CONFIG_DIR/out" ]; then echo '{"loggedIn":false}'; exit 1; fi
    if [ -f "$CLAUDE_CONFIG_DIR/ends" ]; then
      printf '{"loggedIn":true,"email":"me@example.com","loginExpiresAt":"%s"}' "$(cat "$CLAUDE_CONFIG_DIR/ends")"
    else echo '{"loggedIn":true,"email":"me@example.com"}'; fi ;;
  "auth login"|"auth logout") [ ! -f "$CLAUDE_CONFIG_DIR/stuck" ] ;;
  fail) exit 7 ;;
  where) echo "$CLAUDE_CONFIG_DIR" ;;
  profile) echo "profile ${ENVAI_PROFILE-unset}" ;;
  *) echo "claude ran: $*" ;;
esac
"#;

/// The Claude that is there without envai.
const USUAL: &str = r#"#!/bin/sh
[ "$1" = profile ] && { echo "usual profile ${ENVAI_PROFILE-unset}"; exit 0; }
echo "usual claude on ${CLAUDE_CONFIG_DIR-nothing}: $*"
"#;

struct Cli {
    world: World,
    nest: Nest,
}

impl Cli {
    fn new() -> Self {
        let world = World::new();
        world.sandbox_programs("usual");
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

    fn command(&self, cwd: &Path, args: &[&str]) -> Command {
        let home = self.world.home.to_str().unwrap();
        let mut command = Command::new(env!("CARGO_BIN_EXE_envai"));
        command
            .args(args)
            .current_dir(cwd)
            .env_clear()
            .env("PATH", format!("{home}/usual:/usr/bin:/bin"))
            .envs([("SHELL", "/bin/zsh"), ("HOME", home)])
            .env("HTTPS_PROXY", "http://127.0.0.1:9")
            .stdin(Stdio::null());
        command
    }

    fn at(&self, cwd: &Path, args: &[&str]) -> Output {
        self.command(cwd, args).output().unwrap()
    }

    /// In a terminal that names a profile itself, as direnv makes it.
    fn with_envrc(&self, cwd: &Path, args: &[&str]) -> (bool, String) {
        let profile = self.world.home.join(".claude-hand");
        let mut command = self.command(cwd, args);
        said(&command.env("CLAUDE_CONFIG_DIR", profile).output().unwrap())
    }

    /// Whether it went well, and everything it said.
    fn run(&self, dir: &str, args: &[&str]) -> (bool, String) {
        said(&self.at(&self.dir(dir), args))
    }

    /// A folder of the home, there from now on.
    fn dir(&self, dir: &str) -> PathBuf {
        let dir = self.world.home.join(dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A profile made by `envai add`, with a Claude in it.
    fn made(&self, name: &str) -> Nest {
        let home = self.world.paths.profiles_dir().join(name).join("home");
        self.shared(home, name)
    }

    /// A profile made by hand, as `~/.claude-hand` is.
    fn by_hand(&self) -> Nest {
        self.world.write(".claude-hand/.claude.json", "{}");
        self.shared(self.world.home.join(".claude-hand"), "hand")
    }

    fn shared(&self, home: PathBuf, name: &str) -> Nest {
        fs::create_dir_all(&home).unwrap();
        let nest = Nest::on_profile(&self.world.home, &home, &self.world.paths);
        nest.create().unwrap();
        let mut record = self.world.install(&nest, CLAUDE);
        record.config.channel = "2.1.330".parse().unwrap();
        self.store()
            .update(|r| {
                r.profiles.insert(home.clone(), record);
                r.names.insert(home, name.into());
                Ok(())
            })
            .unwrap();
        nest
    }

    /// Puts a Claude of its own into the PATH, as every Mac here has.
    fn usual(&self) {
        use std::os::unix::fs::PermissionsExt;
        let file = self.world.write("usual/claude", USUAL);
        fs::set_permissions(file, fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn registry(&self) -> Registry {
        self.store().load().unwrap()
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

fn said(output: &Output) -> (bool, String) {
    let said = [&output.stdout[..], &output.stderr].concat();
    (output.status.success(), String::from_utf8(said).unwrap())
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

/// The agent is told its profile's name, for a status line to show; one
/// left by an agent around it is not passed on.
#[test]
fn claude_is_told_the_name_of_its_profile() {
    let cli = Cli::new();
    let told = |args: &[&str]| {
        let output = cli
            .command(cli.nest.root(), args)
            .env("ENVAI_PROFILE", "stale")
            .output()
            .unwrap();
        String::from_utf8(output.stdout).unwrap()
    };
    assert_eq!(told(&["run", "--", "profile"]), "profile app\n");
}

/// The program's own help lists its commands in sections, by `--help`, `-h`
/// and `help` alike; a mistyped command still fails as clap fails it.
#[test]
fn the_top_level_help_lists_the_commands_in_sections() {
    let cli = Cli::new();
    for args in [&["--help"][..], &["-h"], &["help"]] {
        let help = cli.ok(args);
        let mut at = 0;
        for heading in [
            "\nProfiles:\n",
            "\nAgents and installation:\n",
            "\nSessions and coordination:\n",
            "\nUsage and diagnostics:\n",
            "\nProtection:\n",
            "\nOptions:\n",
        ] {
            at += help[at..]
                .find(heading)
                .unwrap_or_else(|| panic!("{args:?} {heading}\n{help}"));
        }
        assert!(!help.contains("Commands:"), "{help}");
    }
    let output = cli.at(cli.nest.root(), &["nope"]);
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn every_setting_stands_apart_from_its_value_in_one_column() {
    let said = Cli::new().ok(&["config"]);
    let columns: Vec<_> = Key::ALL
        .iter()
        .map(|key| {
            let name = format!("  {} ", key.name());
            let mut lines = said.lines();
            let line = lines.find(|line| line.starts_with(&name));
            let line = line.unwrap_or_else(|| panic!("{name:?} in {said}"));
            let value = line[name.len()..].trim_start();
            assert!(!value.is_empty(), "{line}");
            let help = lines.next().unwrap();
            assert_eq!(help.trim_start(), key.help());
            (line.len() - value.len(), help.len() - key.help().len())
        })
        .collect();
    let (first, _) = columns[0];
    assert!(columns.iter().all(|it| *it == (first, first)), "{said}");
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
        &["remove", "--yes"],
    ] {
        let output = cli.at(&cli.world.home, args);
        assert!(!output.status.success(), "{args:?}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains("envai use"),
            "{args:?}"
        );
    }
    let (ok, told) = said(&cli.at(&cli.world.home, &["doctor"]));
    assert!(
        ok && told.contains("your usual Claude"),
        "doctor checks what current names here, the default: {told}"
    );
    assert_eq!(cli.calls(), "");
    let quiet = cli.at(&cli.world.home, &["which", "--quiet"]);
    assert_eq!(
        (quiet.status.code(), quiet.stdout.len(), quiet.stderr.len()),
        (Some(1), 0, 0)
    );
    let which = cli.at(&cli.world.home, &["which"]);
    assert_eq!(which.status.code(), Some(1));
    let said = String::from_utf8_lossy(&which.stderr);
    assert!(
        said.contains(
            "no envai override for Claude here: claude starts directly, as it would without envai"
        ) && !said.contains("no profile is set"),
        "which says only that envai does not stand in front of claude here: {said}"
    );
}

#[test]
fn above_the_folder_every_command_points_down_to_it() {
    let cli = Cli::new();
    for args in [&["login"][..], &["run"], &["status"]] {
        let output = cli.at(&cli.world.home.join("work"), args);
        assert!(!output.status.success());
        let said = String::from_utf8(output.stderr).unwrap();
        assert!(said.contains("    cd ~/work/app\n"), "{args:?}: {said}");
    }
    let which = cli.at(&cli.world.home.join("work"), &["which"]);
    let said = String::from_utf8(which.stderr).unwrap();
    assert!(
        !which.status.success() && !said.contains("cd ") && said.contains("no envai override"),
        "which suggests no folder of its own: {said}"
    );
    let aside = cli.world.home.join("aside");
    fs::create_dir(&aside).unwrap();
    let said = String::from_utf8(cli.at(&aside, &["login"]).stderr).unwrap();
    assert!(
        !said.contains("cd ") && said.contains("envai use"),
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
    let planted = cloned.join(".envai/bin");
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
fn the_status_of_a_folder_says_its_profiles_windows_once_it_has_transcripts() {
    let cli = Cli::new();
    assert!(
        !cli.ok(&["status"]).contains("Limits"),
        "no transcript, nothing to say"
    );
    let transcript = cli.nest.profile().join("projects/-work-app/a.jsonl");
    fs::create_dir_all(transcript.parent().unwrap()).unwrap();
    fs::write(&transcript, "").unwrap();
    let status = cli.ok(&["status"]);
    assert!(
        status.contains("Limits    5 h: no message in it · week 0 tokens"),
        "{status}"
    );
}

/// The day is Claude's own word; envai only reads it and says it.
#[test]
fn the_status_says_when_the_login_of_the_folder_ends() {
    let cli = Cli::new();
    assert!(
        !cli.ok(&["status"]).contains("Login "),
        "an older Claude says nothing"
    );
    let ends = cli.nest.profile().join("ends");
    fs::write(&ends, "2000-01-01T00:00:00Z").unwrap();
    let status = cli.ok(&["status"]);
    assert!(
        status.contains("Login     ended") && status.contains("/login in Claude renews it"),
        "{status}"
    );
    fs::write(&ends, "9999-01-01T00:00:00Z").unwrap();
    let status = cli.ok(&["status"]);
    assert!(
        status.contains("Login     ends in ") && !status.contains("renews it"),
        "{status}"
    );
    let json: Value = serde_json::from_str(&cli.ok(&["status", "--json"])).unwrap();
    assert_eq!(json["account"]["loginExpiresAt"], "9999-01-01T00:00:00Z");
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
    let own = &json[1];
    assert_eq!((&own["name"], &own["kind"]), (&"app".into(), &"own".into()));
    assert_eq!(own["folders"][cli.nest.root().to_str().unwrap()], "own");
    assert!(own["record"]["installed"].is_object());
    assert!(
        cli.ok(&[]).contains("~/work/app"),
        "no terminal, no dashboard"
    );
}

/// Now in milliseconds: a session of an older Claude, which says no start
/// of its process, counts only while its process started before it.
fn now() -> u64 {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    since.unwrap().as_millis() as u64
}

#[test]
fn a_claude_in_a_temporary_folder_is_not_listed_as_running() {
    let cli = Cli::new();
    let pid = std::process::id();
    let said = |n: u32, cwd: &str| {
        let session = format!(
            r#"{{"pid":{pid},"sessionId":"s{n}","cwd":"{cwd}","startedAt":{}}}"#,
            now() + u64::from(n)
        );
        let file = cli.nest.profile().join(format!("sessions/{n}.json"));
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, session).unwrap();
    };
    said(1, "/w/app");
    let passing = Path::new("/tmp").canonicalize().unwrap().join("summary");
    said(2, passing.to_str().unwrap());
    let json: Value = serde_json::from_str(&cli.ok(&["list", "--json"])).unwrap();
    let running = &json[1]["running"];
    assert_eq!(running.as_array().map(Vec::len), Some(1), "{running}");
    assert_eq!(running[0]["folder"], "/w/app");
}

/// The profile here is pinned to the Claude installed for it.
#[test]
fn a_session_on_another_claude_than_the_next_start_is_told_to_restart() {
    let cli = Cli::new();
    let pid = std::process::id();
    let installed = cli.record().unwrap().installed.unwrap().version;
    let said = |n: u32, more: &str| {
        let session = format!(
            r#"{{"pid":{pid},"sessionId":"s{n}","cwd":"/w/app","startedAt":{}{more}}}"#,
            now() + u64::from(n)
        );
        let file = cli.nest.profile().join(format!("sessions/{n}.json"));
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, session).unwrap();
    };
    said(1, r#","version":"1.0.0""#);
    said(2, &format!(r#","version":"{installed}""#));
    said(3, r#","version":"1.0.0","entrypoint":"claude-desktop""#);
    let json: Value = serde_json::from_str(&cli.ok(&["list", "--json"])).unwrap();
    let into: Vec<Value> = json[1]["running"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["restartsInto"].clone())
        .collect();
    assert_eq!(
        into,
        [Value::from(installed.to_string()), Value::Null, Value::Null]
    );
    let list = cli.ok(&["list"]);
    assert_eq!(
        list.matches(&format!("runs 1.0.0, restart for {installed}"))
            .count(),
        1,
        "{list}"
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
    let cache = &cli.world.paths.cache_dir;
    let kept = envai::core::limits::kept_at(cache, &cli.nest.profile());
    let other = envai::core::limits::kept_at(cache, &cli.world.home.join("other"));
    let plant = || {
        for file in [&kept, &other] {
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, "{}").unwrap();
        }
    };
    plant();
    let said = cli.ok(&["login"]);
    assert!(!kept.exists(), "another login's limits are forgotten");
    assert!(other.exists(), "another profile's are kept");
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
    plant();
    cli.ok(&["logout"]);
    assert!(!kept.exists(), "signed out: forgotten");
    assert!(cli.calls().contains("auth login\n") && cli.calls().contains("auth logout\n"));
    plant();
    fs::write(cli.nest.profile().join("stuck"), "").unwrap();
    assert!(cli.fails(&["logout"]).contains("did not sign out"));
    assert!(kept.exists(), "not signed out: kept");
    assert!(cli.fails(&["login"]).contains("did not sign in"));
    assert!(kept.exists(), "not signed in: kept");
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

#[test]
fn the_terminal_can_be_left_alone_and_zsh_can_live_elsewhere() {
    let cli = Cli::new();
    let with = |name, value: &str| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_envai"));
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
    with("ENVAI_KEEP_SHELL", "1");
    assert!(!cli.world.home.join(".zshrc").exists());
    let away = cli.world.home.join("zsh");
    with("ZDOTDIR", away.to_str().unwrap());
    assert!(away.join(".zshrc").exists() && !cli.world.home.join(".zshrc").exists());
}

/// The proxy leads nowhere, so an attempt to download is a failure here.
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
    let trashed = cli.world.trashed("envai app");
    assert!(said.contains(&cli.world.shown(&trashed)), "{said}");
    assert!(!said.contains("Keychain"));
    assert!(cli.record().is_none() && !cli.nest.dir().exists());
    let calls = trashed.join("home/calls");
    assert!(fs::read_to_string(calls).unwrap().contains("auth logout"));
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
        let store = store_name(Os::here());
        assert!(said.contains(store), "{damage}: {said}");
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
    fs::create_dir_all(free.join(".envai")).unwrap();
    fs::write(free.join(".envai/x"), "x").unwrap();
    git(&free, &["add", "-f", ".envai/x"]);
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
    let planted = free.join(".envai/home/settings.json");
    fs::create_dir_all(planted.parent().unwrap()).unwrap();
    fs::write(&planted, "{}").unwrap();
    let output = cli.at(&free, &["init", "--yes"]);
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("did not make it"),
        "{output:?}"
    );
    fs::remove_dir_all(free.join(".envai")).unwrap();
    std::os::unix::fs::symlink("/nowhere", free.join(".envai")).unwrap();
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
    if Os::here() == Os::Linux {
        // A script has no signature to fail on a Mac; on Linux no build has
        // one of its own, and what fails is a binary replaced.
        fs::write(cli.nest.binary(), "evil").unwrap();
    }
    let output = cli.at(cli.nest.root(), &["doctor"]);
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("Signed by Anthropic"));
    assert!(String::from_utf8_lossy(&output.stderr).contains("1 check failed"));
}

#[test]
fn shell_prints_a_hook_or_says_which_it_knows() {
    let cli = Cli::new();
    for shell in ["zsh", "bash", "fish"] {
        assert!(cli.ok(&["shell", shell]).contains("envai which --quiet"));
    }
    assert!(cli.fails(&["shell", "tcsh"]).contains("zsh, bash or fish"));
}

#[test]
fn a_folder_uses_the_profile_it_was_told_to() {
    let cli = Cli::new();
    let client = cli.made("client");
    let (dir, home) = (cli.dir("w/a"), client.profile().display().to_string());
    let (ok, said) = cli.run("w/a", &["use", "client"]);
    assert!(ok && said.contains("~/w/a uses client") && said.contains("Open a new terminal"));
    assert_eq!(
        cli.run("w/a/deep", &["run", "where"]),
        (true, format!("{home}\n"))
    );
    assert_eq!(
        cli.run("w/a/deep", &["which"]),
        (true, format!("{}\n", dir.display()))
    );
    assert!(!cli.run("w/b", &["run", "where"]).0);
    assert!(
        !dir.join(".envai").exists(),
        "nothing is put into the folder"
    );
    assert!(
        cli.run("w", &["use", "client", "b"])
            .1
            .contains("~/w/b uses client")
    );
    let profiles = cli.ok(&["ls"]);
    assert!(
        profiles.contains("~/w/a") && profiles.contains("~/w/b"),
        "{profiles}"
    );
    let (ok, said) = cli.run("w/a", &["unuse"]);
    assert!(ok && said.contains("~/w/a is back on main"), "{said}");
    assert!(cli.run("w/a", &["unuse"]).1.contains("was not told"));
    assert!(cli.run("", &["unuse", "w/b"]).0);
    assert!(cli.registry().folders.is_empty());
}

#[test]
fn unuse_says_what_starts_from_now_on() {
    let cli = Cli::new();
    let client = cli.made("client").profile();
    for dir in ["w", "w/a", "w/gone"] {
        assert!(cli.run(dir, &["use", "client"]).0);
    }
    assert!(cli.run("w/a", &["unuse"]).1.contains("back on client"));
    fs::remove_dir(cli.dir("w/gone")).unwrap();
    assert!(
        cli.run("w", &["unuse", "gone"]).0,
        "also of a folder that is no more"
    );
    assert_eq!(cli.registry().folders, [(cli.dir("w"), client)].into());
}

#[test]
fn use_refuses_what_cannot_work() {
    let cli = Cli::new();
    cli.made("client");
    cli.dir("w");
    for (dir, args, why) in [
        ("w", &["use"][..], "say which profile"),
        ("w", &["use", "x"], "there is no profile 'x'"),
        ("w", &["use", "app"], "lives inside ~/work/app"),
        ("", &["use", "client"], "whole home"),
        ("w", &["use", "client", "gone"], "gone"),
        ("w", &["default", "app"], "lives inside ~/work/app"),
        ("w", &["default", "x"], "there is no profile 'x'"),
    ] {
        let (ok, said) = cli.run(dir, args);
        assert!(!ok && said.contains(why), "{args:?}: {said}");
    }
    assert!(cli.registry().folders.is_empty() && cli.registry().default.is_none());
}

#[test]
fn a_folder_goes_back_to_its_own_login() {
    let cli = Cli::new();
    cli.made("client");
    cli.ok(&["use", "client"]);
    assert!(cli.ok(&["run", "where"]).contains("profiles/client/home"));
    cli.ok(&["use", "app"]);
    assert!(cli.ok(&["run", "where"]).contains("work/app/.envai/home"));
    assert!(cli.registry().folders.is_empty());
    assert_eq!(
        cli.ok(&["run", "--profile", "app", "hi"]),
        "claude ran: hi\n"
    );
    assert!(
        cli.ok(&["run", "--profile", "client", "where"])
            .contains("profiles/client")
    );
    let (ok, said) = cli.run("w", &["run", "--profile", "app", "hi"]);
    assert!(!ok && said.contains("works only in"), "{said}");
}

/// Nothing of envai is between the person and the usual Claude, and an
/// `.envrc` does not put another account under it.
#[test]
fn main_is_claude_as_it_is() {
    let cli = Cli::new();
    cli.usual();
    cli.by_hand();
    let dir = cli.dir("w");
    let usual = (true, "usual claude on nothing: hi\n".to_string());
    assert_eq!(cli.run("w", &["run", "--profile", "main", "hi"]), usual);
    assert_eq!(
        cli.run("w", &["run", "--profile", "main", "profile"]),
        (true, "usual profile main\n".to_string()),
        "the usual one is told its name too"
    );
    assert!(
        !cli.run("w", &["run", "hi"]).0,
        "the terminal starts claude itself"
    );
    assert!(cli.run("w", &["use", "main"]).0);
    assert_eq!(
        cli.with_envrc(&dir, &["which", "--quiet"]),
        (true, String::new())
    );
    assert_eq!(cli.with_envrc(&dir, &["run", "hi"]), usual);
    let (_, current) = cli.with_envrc(&dir, &["current"]);
    assert!(
        current.contains("main") && current.contains("~/w"),
        "{current}"
    );
    for verb in ["login", "logout", "update", "remove"] {
        for args in [&[verb][..], &[verb, "main"]] {
            let (ok, said) = cli.run("w", args);
            assert!(
                !ok && said.contains("use claude itself"),
                "{args:?}: {said}"
            );
        }
    }
    for args in [&["doctor"][..], &["doctor", "main"]] {
        let (ok, said) = cli.run("w", args);
        assert!(
            ok && said.contains("your usual Claude: envai checks only codeglance here"),
            "only codeglance, which envai keeps there: {args:?}: {said}"
        );
    }
    assert!(
        !cli.run("w", &["config", "--profile", "main", "confine", "on"])
            .0
    );
    assert!(cli.run("w", &["unuse"]).0);
}

#[test]
fn what_the_terminal_names_goes_before_the_default() {
    let cli = Cli::new();
    cli.by_hand();
    cli.made("client");
    let dir = cli.dir("w");
    assert_eq!(cli.ok(&["default"]), "main\n");
    assert!(cli.run("w", &["default", "client"]).0);
    assert_eq!(cli.ok(&["default"]), "client\n");
    assert!(
        cli.run("w", &["run", "where"])
            .1
            .contains("profiles/client")
    );
    assert!(cli.run("w", &["current"]).1.contains("client"));
    assert!(!cli.with_envrc(&dir, &["which", "--quiet"]).0);
    let (_, current) = cli.with_envrc(&dir, &["current"]);
    assert!(current.contains("hand"), "{current}");
    let mut empty = cli.command(&dir, &["which", "--quiet"]);
    assert!(
        empty
            .env("CLAUDE_CONFIG_DIR", "")
            .status()
            .unwrap()
            .success()
    );
    let app = cli.nest.root();
    assert!(
        cli.with_envrc(app, &["run", "where"])
            .1
            .contains(".envai/home")
    );
    assert!(cli.run("w", &["use", "client"]).0);
    assert!(
        cli.with_envrc(&dir, &["which", "--quiet"]).0,
        "what was said goes first"
    );
    assert!(cli.run("w", &["default", "main"]).0);
    assert_eq!(cli.registry().default, None);
}

/// Where nobody asked for a profile of the folder's own, its parents are read
/// as Claude always reads them.
#[test]
fn only_a_told_folder_is_shut_from_its_parents() {
    let cli = Cli::new();
    let client = cli.made("client");
    cli.dir("w/told/deep");
    cli.run("w/told", &["use", "client"]);
    let shuts = |dir: &str| {
        fs::remove_dir_all(client.settings_dir()).ok();
        assert!(cli.run(dir, &["run", "--profile", "client", "hi"]).0);
        let file = fs::read_dir(client.settings_dir()).unwrap().next().unwrap();
        let text = fs::read_to_string(file.unwrap().path()).unwrap();
        text.contains(&format!("{}/CLAUDE.md", cli.world.home.join("w").display()))
    };
    assert!(shuts("w/told") && shuts("w/told/deep"));
    assert!(!shuts("w/free"));
    cli.ok(&["run", "hi"]);
    let file = fs::read_dir(cli.nest.settings_dir())
        .unwrap()
        .next()
        .unwrap();
    let text = fs::read_to_string(file.unwrap().path()).unwrap();
    let above = cli.world.home.join("work/CLAUDE.md");
    assert!(
        text.contains(above.to_str().unwrap()),
        "a login of its own is shut too"
    );
}

#[test]
fn a_profile_is_made_whole_or_not_at_all() {
    let cli = Cli::new();
    let (ok, said) = cli.run("w", &["add", "new", "--base", "~/gone"]);
    assert!(!ok, "{said}");
    assert!(!cli.run("w", &["add", "app"]).0);
    assert!(!cli.run("w", &["add", "../x"]).0);
    assert!(cli.registry().profiles.is_empty() && !cli.world.paths.profiles_dir().exists());
    cli.world.write("base/CLAUDE.md", "x");
    let (ok, said) = cli.run("w", &["add", "new", "--base", "~/base"]);
    assert!(
        !ok && said.contains("cannot reach"),
        "nothing to download from: {said}"
    );
    let home = cli.world.paths.profiles_dir().join("new/home");
    let record = &cli.registry().profiles[&home];
    assert_eq!(record.config.base, Some(cli.world.home.join("base")));
    cli.run("w", &["alias", "new", "old"]);
    cli.run("w", &["add", "new"]);
    assert!(cli.world.paths.profiles_dir().join("new-2/home").is_dir());
    assert_eq!(cli.registry().names.len(), 2);
}

#[test]
fn another_name_is_the_same_profile() {
    let cli = Cli::new();
    let client = cli.made("client");
    cli.run("w", &["use", "client"]);
    assert!(
        cli.ok(&["alias", "client", "acme"])
            .contains("client is called acme")
    );
    assert!(
        cli.run("w", &["run", "where"])
            .1
            .contains("profiles/client/home")
    );
    assert!(
        cli.ok(&["alias", "main", "mine"])
            .contains("main is called mine")
    );
    assert_eq!(cli.ok(&["default"]), "mine\n");
    assert!(cli.ok(&["status", "acme"]).contains("2.1.330"));
    for (old, new) in [
        ("acme", "mine"),
        ("acme", "a b"),
        ("client", "x"),
        ("acme", "acme"),
    ] {
        assert!(!cli.run("w", &["alias", old, new]).0, "{old} {new}");
    }
    assert_eq!(cli.registry().names[&client.profile()], "acme");
}

#[test]
fn a_named_profile_is_reached_from_anywhere() {
    let cli = Cli::new();
    let client = cli.made("client");
    let (ok, said) = cli.run("w", &["login", "client"]);
    assert!(
        ok && said.contains("Signed in as me@example.com\n"),
        "{said}"
    );
    assert!(
        !said.contains("to start it") && !said.contains("new terminal"),
        "not used here: {said}"
    );
    cli.run("w", &["use", "client"]);
    assert!(
        cli.run("w", &["login"])
            .1
            .contains("Type claude in ~/w to start it")
    );
    assert!(
        cli.run("w", &["login", "app"])
            .1
            .contains("only in this folder")
    );
    assert!(cli.run("x", &["logout", "client"]).0);
    let calls = fs::read_to_string(client.profile().join("calls")).unwrap();
    assert!(calls.contains("auth login") && calls.contains("auth logout"));
    assert!(
        cli.run("x", &["config", "--profile", "client", "confine", "on"])
            .0
    );
    assert!(cli.registry().profiles[&client.profile()].config.confine);
    assert!(cli.run("x", &["update", "client"]).1.contains("already"));
    // The script has no signature to pass a Mac's check; on Linux nothing fails.
    let healthy = cli.run("x", &["doctor", "client"]).0;
    assert_eq!(healthy, Os::here() == Os::Linux);
    let (_, said) = cli.run("x", &["update", "client", "--to", "2.1.331"]);
    assert!(said.contains("cannot reach"), "{said}");
    let channel = cli.registry().profiles[&client.profile()]
        .config
        .channel
        .to_string();
    assert_eq!(channel, "2.1.331");
    assert!(!cli.run("x", &["update", "client", "--to", "newest"]).0);
}

#[test]
fn a_profile_made_by_hand_asks_and_goes_to_the_trash() {
    let cli = Cli::new();
    let hand = cli.by_hand();
    cli.run("w", &["use", "hand"]);
    cli.run("w", &["default", "hand"]);
    assert!(cli.run("w", &["run", "where"]).1.contains(".claude-hand"));

    let (ok, said) = cli.run("w", &["rm", "--yes"]);
    assert!(!ok && said.contains("Say its name"), "{said}");

    let (ok, said) = cli.run("w", &["rm", "hand"]);
    assert!(!ok && said.contains("--yes"), "{said}");
    assert!(hand.profile().exists());
    assert_eq!(cli.registry().folders.len(), 1);

    let (ok, said) = cli.run("w", &["rm", "hand", "--yes"]);
    let trashed = cli.world.trashed("envai .claude-hand");
    assert!(ok && said.contains(&cli.world.shown(&trashed)), "{said}");
    assert!(!hand.profile().exists() && !hand.dir().exists());
    assert!(
        fs::read_to_string(trashed.join("calls"))
            .unwrap()
            .contains("auth logout")
    );
    let left = cli.registry();
    assert!(left.profiles.is_empty() && left.names.is_empty() && left.folders.is_empty());
    assert!(left.default.is_none());

    // A hand-made profile envai never ran is also trashed cleanly.
    cli.world.write(".claude-raw/.claude.json", "{}");
    let raw = cli.world.home.join(".claude-raw");
    let (ok, said) = cli.run("w", &["rm", "raw", "--yes"]);
    let trashed_raw = cli.world.trashed("envai .claude-raw");
    assert!(
        ok && said.contains(&cli.world.shown(&trashed_raw)),
        "{said}"
    );
    assert!(!raw.exists() && trashed_raw.join(".claude.json").exists());

    // The usual profile stays refused.
    cli.world.write(".claude/.claude.json", "{}");
    let (ok, said) = cli.run("w", &["rm", "main", "--yes"]);
    assert!(!ok && said.contains("usual Claude"), "{said}");
    assert!(cli.world.home.join(".claude").exists());
}

#[test]
fn a_profile_nobody_set_up_yet_shows_what_it_can() {
    let cli = Cli::new();
    cli.world.write(".claude-new/.claude.json", "{}");
    let (ok, said) = cli.run("w", &["status", "new"]);
    assert!(ok, "{said}");
    let (ok, said) = cli.run("w", &["use", "new"]);
    assert!(
        !ok && said.contains("cannot reach"),
        "its Claude is put in by itself: {said}"
    );
    assert!(!cli.run("w", &["default", "new"]).0);
    assert!(cli.registry().default.is_none());
    let (ok, said) = cli.run("w", &["config", "--profile", "new", "confine", "on"]);
    assert!(ok && said.contains("confine is on"), "{said}");
    let home = cli.world.home.join(".claude-new");
    assert!(cli.registry().profiles[&home].config.confine);
    assert!(cli.registry().folders.is_empty());
}

#[test]
fn a_shared_profile_is_removed_by_its_name() {
    let cli = Cli::new();
    let client = cli.made("client");
    cli.run("w", &["use", "client"]);
    cli.run("w", &["default", "client"]);
    let (ok, said) = cli.run("w", &["rm", "--yes"]);
    assert!(!ok && said.contains("Say its name"), "{said}");
    assert!(cli.run("w", &["rm", "client"]).1.contains("--yes"));
    assert!(client.profile().exists());
    let (ok, said) = cli.run("w", &["rm", "client", "--yes"]);
    let trashed = cli.world.shown(&cli.world.trashed("envai client"));
    assert!(ok && said.contains(&trashed), "{said}");
    assert!(!client.dir().exists());
    let left = cli.registry();
    assert!(left.profiles.is_empty() && left.names.is_empty() && left.folders.is_empty());
    assert!(left.default.is_none() && left.nests.len() == 1);
    assert!(cli.world.home.join("w").exists(), "the folder itself stays");
}

#[test]
fn versions_say_who_uses_them() {
    let cli = Cli::new();
    cli.made("client");
    cli.dir(".local/share/claude/versions/2.1.9");
    cli.dir(".local/share/claude/versions/notes");
    let said = cli.ok(&["versions"]);
    let lines: Vec<_> = said.lines().collect();
    assert_eq!(lines.len(), 2, "{said}");
    assert!(lines[0].contains("2.1.330") && lines[0].contains("client, app"));
    assert!(lines[1].contains("2.1.9") && lines[1].contains("not used"));
    for (target, used) in [("versions/2.1.9", true), ("versions/odd", false)] {
        let link = cli.dir(".local/bin").join("claude");
        fs::remove_file(&link).ok();
        std::os::unix::fs::symlink(target, link).unwrap();
        let said = cli.ok(&["versions"]);
        let line = said.lines().last().unwrap();
        assert_eq!(line.contains("main"), used, "{said}");
    }
}

#[test]
fn current_says_what_claude_starts() {
    let cli = Cli::new();
    assert!(cli.ok(&["current"]).contains("app"));
    assert!(cli.run("w", &["current"]).1.contains("main"));
    let stranger = cli.dir("stranger");
    let mut command = cli.command(&stranger, &["current"]);
    let (ok, said) = said(&command.env("CLAUDE_CONFIG_DIR", "/opt/x").output().unwrap());
    assert!(ok && said.contains("/opt/x"), "{said}");
}

#[test]
fn what_was_never_installed_is_removed_without_a_download() {
    let cli = Cli::new();
    assert!(!cli.run("w", &["add", "new"]).0);
    let (ok, said) = cli.run("w", &["rm", "new", "--yes"]);
    assert!(ok && !said.contains("Keychain"), "{said}");
    assert!(cli.registry().profiles.is_empty());
}

/// Anything but an answer must not end in another account.
#[test]
fn a_list_that_cannot_be_read_is_not_a_no() {
    let cli = Cli::new();
    fs::write(cli.world.paths.registry_file(), "{").unwrap();
    let quiet = cli.at(cli.nest.root(), &["which", "--quiet"]);
    assert_eq!((quiet.status.code(), quiet.stderr.len()), (Some(2), 0));
    assert!(cli.fails(&["which"]).contains("not readable"));
}

/// Not even knowing where it is, it must not say no.
#[test]
fn a_terminal_without_a_home_is_not_a_no() {
    let cli = Cli::new();
    let ask = |args: &[&str]| {
        let mut command = cli.command(cli.nest.root(), args);
        command.env_remove("HOME").output().unwrap()
    };
    assert_eq!(ask(&["which", "--quiet"]).status.code(), Some(2));
    assert_eq!(ask(&["which"]).status.code(), Some(1));
    assert_eq!(ask(&["status"]).status.code(), Some(1));
}

/// A value of a variable can be a token, and a screen can be shared.
#[test]
fn the_values_of_variables_are_told_only_when_asked() {
    let cli = Cli::new();
    let set = cli.ok(&["config", "env", "TOKEN=s3cret,B=two"]);
    assert_eq!(set, "env is B,TOKEN (values hidden)\n");
    for args in [
        &["config"][..],
        &["status"],
        &["status", "--json"],
        &["list", "--json"],
    ] {
        let said = cli.ok(args);
        assert!(!said.contains("s3cret"), "{args:?}: {said}");
    }
    assert!(
        cli.ok(&["list", "--json"])
            .contains("\"TOKEN\": \"hidden\"")
    );
    assert_eq!(cli.ok(&["config", "env"]), "B=two,TOKEN=s3cret\n");
    assert_eq!(cli.record().unwrap().config.env["TOKEN"], "s3cret");
    assert_eq!(cli.ok(&["config", "env", "none"]), "env is none\n");
}

#[test]
fn every_page_about_a_profile_says_whose_it_is() {
    let cli = Cli::new();
    cli.made("work");
    for args in [&["status"][..], &["config"]] {
        assert!(
            cli.ok(args).starts_with("● app  ~/work/app\n\n"),
            "{args:?}"
        );
    }
    let doctor = cli.at(cli.nest.root(), &["doctor", "work"]);
    let said = String::from_utf8(doctor.stdout).unwrap();
    assert!(said.starts_with("● work  ~/work/app\n\n"), "{said}");
}

#[test]
fn an_error_carries_no_codes_to_the_terminal() {
    let cli = Cli::new();
    let said = cli.fails(&["use", "a\u{1b}[2Jb"]);
    assert!(
        said.contains("a\u{fffd}[2Jb") && !said.contains('\u{1b}'),
        "{said:?}"
    );
    let base = cli.dir("x\u{1b}[2Jy");
    fs::write(base.join("settings.json"), "{").unwrap();
    cli.ok(&["config", "base", "~/x\u{1b}[2Jy"]);
    let said = cli.fails(&["run"]);
    assert!(
        said.contains("not valid JSON") && !said.contains('\u{1b}'),
        "{said:?}"
    );
}

#[test]
fn a_lost_claude_says_how_to_get_it_back() {
    let cli = Cli::new();
    fs::remove_file(cli.nest.binary()).unwrap();
    assert!(cli.fails(&["status"]).contains("Run envai update"));
}

#[test]
fn a_login_of_its_own_ends_what_the_folder_was_told() {
    let cli = Cli::new();
    cli.made("client");
    cli.ok(&["use", "client"]);
    cli.ok(&["init", "--yes"]);
    assert!(cli.ok(&["run", "where"]).contains("work/app/.envai/home"));
}

/// Makes this the version `claude` is without envai.
fn usual_is(cli: &Cli, version: &str) {
    let link = cli.dir(".local/bin").join("claude");
    let _ = fs::remove_file(&link);
    std::os::unix::fs::symlink(format!("../share/claude/versions/{version}"), link).unwrap();
}

/// Nothing can be downloaded here: what could not be done is said, and Claude
/// starts all the same.
#[test]
fn a_claude_that_cannot_follow_the_usual_one_starts_as_it_is() {
    let cli = Cli::new();
    let profile = cli.made("work");
    let follow = |nest: &Nest| {
        cli.store()
            .update(|r| {
                r.record_mut(nest).unwrap().config.channel = "usual".parse()?;
                Ok(())
            })
            .unwrap();
    };
    follow(&cli.nest);
    follow(&profile);
    for (args, version, says) in [
        (&["run", "hi"][..], None, false),
        (&["run", "hi"], Some("2.1.330"), false),
        (&["run", "hi"], Some("2.1.331"), true),
        (&["run", "--profile", "work", "hi"], Some("2.1.331"), true),
    ] {
        if let Some(version) = version {
            usual_is(&cli, version);
        }
        let output = cli.at(cli.nest.root(), args);
        let said = String::from_utf8(output.stderr).unwrap();
        assert!(output.status.success(), "{args:?} {said}");
        assert_eq!(output.stdout, b"claude ran: hi\n", "{args:?}");
        assert_eq!(said.contains("Claude 2.1.330 starts"), says, "{said}");
    }
    cli.store()
        .update(|r| {
            r.record_mut(&cli.nest).unwrap().config.channel = "2.1.330".parse()?;
            Ok(())
        })
        .unwrap();
    assert!(cli.at(cli.nest.root(), &["run", "hi"]).stderr.is_empty());
}

#[test]
fn update_to_the_usual_version_says_so() {
    let cli = Cli::new();
    usual_is(&cli, "2.1.330");
    let said = cli.ok(&["update", "--to", "usual"]);
    assert!(
        said.contains("already here, the same as your usual Claude"),
        "{said}"
    );
    let channel = cli.record().unwrap().config.channel.to_string();
    assert_eq!(channel, "usual");
    assert!(
        cli.fails(&["update", "--to", "nightly"])
            .contains("usual, stable, latest")
    );
}

#[test]
fn nothing_starts_without_a_claude() {
    let cli = Cli::new();
    cli.store()
        .update(|r| {
            r.record_mut(&cli.nest).unwrap().installed = None;
            Ok(())
        })
        .unwrap();
    assert!(!cli.fails(&["run", "hi"]).contains("cannot reach"));
    cli.world.write(".claude-hand/.claude.json", "{}");
    let (ok, said) = cli.run("aside", &["run", "--profile", "hand", "hi"]);
    assert!(!ok && said.contains("cannot reach"), "{said}");
}

/// `current` names what starts here. Every command that speaks of it must mean
/// the same one, and one that cannot be taken back must be told.
#[test]
fn every_command_means_the_profile_that_current_names() {
    let cli = Cli::new();
    cli.usual();
    cli.world.write(".claude-hand/.claude.json", "{}");
    let dir = cli.dir("w");
    let ask = |args: &[&str]| cli.with_envrc(&dir, args);
    assert!(ask(&["current"]).1.contains("hand"));
    for args in [vec!["status"], vec!["doctor"], vec!["config"]] {
        let (_, said) = ask(&args);
        assert!(
            said.contains("hand") && !said.contains("no profile"),
            "{args:?} {said}"
        );
    }
    for args in [vec!["logout"], vec!["rm", "--yes"]] {
        let (ok, said) = ask(&args);
        assert!(
            !ok && said.contains("no profile is set for this folder: claude starts hand here"),
            "{args:?} {said}"
        );
    }
    let (ok, which) = ask(&["which"]);
    assert!(
        !ok && which.contains("no envai override for Claude here"),
        "the terminal's profile starts without envai in front: {which}"
    );
    let usual = |dir: &Path, args: &[&str]| {
        let mut command = cli.command(dir, args);
        let profile = cli.world.home.join(".claude");
        said(&command.env("CLAUDE_CONFIG_DIR", profile).output().unwrap())
    };
    assert!(usual(&dir, &["current"]).1.contains("main"));
    let (ok, said) = usual(&dir, &["status"]);
    assert!(ok && said.contains("~/.claude"), "{said}");
    assert!(
        usual(&dir, &["run", "hi"])
            .1
            .contains("usual claude on nothing: hi")
    );
    let (ok, said) = usual(&dir, &["doctor"]);
    assert!(
        ok && said.contains("main  your usual Claude"),
        "the terminal names the usual Claude: {said}"
    );
    let plain = |args: &[&str]| self::said(&cli.command(&dir, args).output().unwrap());
    assert!(plain(&["current"]).1.contains("main"));
    for args in [&["run", "hi"][..], &["status"], &["config"], &["logout"]] {
        let (ok, said) = plain(args);
        assert!(
            !ok && said.contains("no profile is set for this folder: claude starts main here"),
            "the one current names: {args:?} {said}"
        );
    }
    let stranger = |args: &[&str]| {
        let mut command = cli.command(&dir, args);
        let profile = cli.world.home.join("elsewhere");
        self::said(&command.env("CLAUDE_CONFIG_DIR", profile).output().unwrap())
    };
    let (ok, said) = stranger(&["run", "hi"]);
    assert!(
        !ok && said.contains("claude starts ~/elsewhere here"),
        "a profile envai does not know goes by its folder: {said}"
    );
    let (ok, told) = plain(&["doctor"]);
    assert!(
        ok && told.contains("main  your usual Claude"),
        "nothing said here: the default current names: {told}"
    );
    let (_, said) = usual(cli.nest.root(), &["run", "where"]);
    assert!(
        said.contains(".envai/home"),
        "what was said goes first: {said}"
    );
}

#[test]
fn the_usual_profile_has_a_status_too() {
    let cli = Cli::new();
    cli.usual();
    assert!(cli.run("told", &["use", "main"]).0);
    for (dir, args) in [("w", vec!["status", "main"]), ("told", vec!["status"])] {
        let (ok, said) = cli.run(dir, &args);
        assert!(
            ok && said.contains("main") && said.contains("~/.claude"),
            "{said}"
        );
    }
    let (ok, said) = cli.run("w", &["status", "main", "--json"]);
    let status: serde_json::Value = serde_json::from_str(&said).unwrap();
    assert!(ok && status["record"].is_null(), "{said}");
    assert_eq!(status["account"]["loggedIn"], false);
    assert!(status["profile"].as_str().unwrap().ends_with("/.claude"));
    for args in [["status", "nobody"], ["status", "--json"]] {
        assert!(!cli.run("w", &args).0);
    }
}

/// With the home folder for its folder it would reach all there is.
#[test]
fn a_confined_claude_does_not_start_in_the_home_folder() {
    let cli = Cli::new();
    let client = cli.made("client");
    let confine = |value: &str| {
        assert!(
            cli.run("w", &["config", "--profile", "client", "confine", value])
                .0
        );
    };
    let start = |cwd: &Path| said(&cli.at(cwd, &["run", "--profile", "client", "where"]));
    let home = &cli.world.home;
    confine("on");
    for dir in [home.as_path(), home.parent().unwrap()] {
        let (ok, said) = start(dir);
        assert!(!ok && said.contains("client is confined"), "{said}");
        assert!(said.contains("holds everything you have"), "{said}");
        assert!(said.contains("--profile client confine off"), "{said}");
    }
    assert!(start(&cli.dir("w")).1.contains("profiles/client"));
    assert!(start(&cli.dir("w/in")).0);
    let status = said(&cli.at(home, &["status", "client"]));
    assert!(
        status.0 && status.1.contains("me@example.com"),
        "{}",
        status.1
    );
    for dir in [cli.dir("w"), cli.dir("w/in"), home.clone()] {
        let there = Nest::on_profile(&dir, &client.profile(), &cli.world.paths);
        fs::remove_dir(passing(&there)).expect("its place in /tmp");
    }
    confine("off");
    assert!(start(home).0);
}

#[test]
fn inside_the_walls_envai_says_why_it_sees_nothing() {
    let cli = Cli::new();
    let list = cli.world.paths.registry_file();
    let mode = |path: &Path, mode| {
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    };
    mode(&list, 0o000);
    for args in [["list"], ["current"], ["doctor"]] {
        let said = cli.fails(&args);
        assert!(said.contains("use a terminal of your own"), "{said}");
    }
    mode(&list, 0o600);
    fs::write(cli.nest.profile().join("out"), "").unwrap();
    assert!(cli.ok(&["status"]).contains("not signed in"));
    let account = cli.nest.profile().join(".claude.json");
    fs::write(&account, "{}").unwrap();
    mode(&account, 0o000);
    assert!(
        cli.ok(&["status"])
            .contains("login cannot be seen from here")
    );
    mode(&account, 0o600);
}

#[test]
fn in_a_sandbox_the_signature_is_left_for_later() {
    let cli = Cli::new();
    let doctor = |sandboxed: bool| {
        let mut command = cli.command(cli.nest.root(), &["doctor"]);
        if sandboxed {
            command.env("SANDBOX_RUNTIME", "1");
        }
        said(&command.output().unwrap())
    };
    if Os::here() == Os::Linux {
        for sandboxed in [false, true] {
            let (_, said) = doctor(sandboxed);
            assert!(
                said.contains("matched a manifest Anthropic signed"),
                "{said}"
            );
        }
        return;
    }
    assert!(doctor(false).1.contains("no valid signature"));
    let (_, said) = doctor(true);
    assert!(said.contains("use a terminal of your own"), "{said}");
}

/// A sandbox lets nothing be written, so Claude cannot be asked. What else is
/// wrong must not look like that.
#[test]
fn a_status_that_cannot_ask_claude_tells_what_it_sees() {
    let cli = Cli::new();
    let account = r#"{"oauthAccount":{"emailAddress":"seen@b.c"}}"#;
    fs::write(cli.nest.profile().join(".claude.json"), account).unwrap();
    let settings = cli.nest.settings_dir();
    let mode = |path: &Path, mode| {
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    };
    mode(&cli.nest.dir(), 0o500);
    fs::remove_dir_all(&settings).unwrap_or_default();
    mode(&settings, 0o500);
    let login = cli.nest.profile().join(".credentials.json");
    fs::write(&login, "{}").unwrap();
    let (ok, said) = said(&cli.at(cli.nest.root(), &["status"]));
    assert!(ok && said.contains("seen@b.c"), "{said}");
    fs::remove_file(&login).unwrap();
    assert!(cli.fails(&["status"]).contains("cannot"), "nothing to tell");
    fs::write(&login, "{}").unwrap();
    mode(&settings, 0o700);
    mode(&cli.nest.dir(), 0o700);
    fs::write(cli.nest.binary(), "replaced").unwrap();
    assert!(!cli.at(cli.nest.root(), &["status"]).status.success());
}

/// Typing `claude` asks `which`: a no sends it past envai, and past the walls.
#[test]
fn commands_held_are_held_however_the_profile_is_started_and_what_opens_them_is_told() {
    let cli = Cli::new();
    cli.by_hand();
    let dir = cli.dir("w");
    let config = |key: &str, value: &str| {
        let args = ["config", "--profile", "hand", key, value];
        let (ok, said) = cli.run("w", &args);
        assert!(ok, "{said}");
    };
    let which = || cli.with_envrc(&dir, &["which", "--quiet"]).0;
    assert!(!which());
    config("sandbox-commands", "on");
    assert!(which(), "the terminal does not go past it");
    let start = || cli.with_envrc(&dir, &["run", "where"]).1;
    assert!(!start().contains("sandbox is wider"));
    cli.world.write(
        "w/.claude/settings.json",
        r#"{"sandbox": {"excludedCommands": ["x"]}}"#,
    );
    let said = start();
    assert!(
        said.contains("sandbox is wider") && said.contains("sets sandbox.excludedCommands"),
        "{said}"
    );
    let shown = cli.run("w", &["status", "hand"]).1;
    assert!(
        shown.contains("commands change only this folder"),
        "{shown}"
    );
    let why = || cli.run("w", &["why", "--profile", "hand", "x"]).1;
    assert!(why().contains("Only its commands are held"), "{}", why());
    config("sandbox-commands", "off");
    assert!(!why().contains("Only its commands"), "{}", why());
}

#[test]
fn a_confined_profile_is_confined_however_it_is_started() {
    let cli = Cli::new();
    cli.by_hand();
    let dir = cli.dir("w");
    let config = |value: &str| {
        let args = ["config", "--profile", "hand", "confine", value];
        assert!(cli.run("w", &args).0);
    };
    let which = || cli.with_envrc(&dir, &["which", "--quiet"]).0;
    assert!(!which(), "nothing holds it, so the terminal has its way");
    config("on");
    assert!(which());
    let (ok, said) = cli.with_envrc(&dir, &["which"]);
    assert!(ok && said.trim() == dir.to_str().unwrap(), "{said}");
    let (ok, said) = cli.with_envrc(&dir, &["run", "where"]);
    assert!(ok && said.contains(".claude-hand"), "{said}");
    let there = Nest::on_profile(&dir, &cli.world.home.join(".claude-hand"), &cli.world.paths);
    fs::remove_dir(passing(&there)).expect("it ran inside the walls");
    assert!(!cli.run("w", &["which", "--quiet"]).0, "another terminal");
    let file = cli
        .world
        .write("w/.envrc", "export CLAUDE_CONFIG_DIR=~/.claude-hand\n");
    let text = fs::read(&file).unwrap();
    let allowed = format!(".local/share/direnv/allow/{}", allowance(&file, &text));
    cli.world.write(&allowed, file.to_str().unwrap());
    let (_, said) = cli.with_envrc(&cli.dir("w/in"), &["which"]);
    assert_eq!(
        said.trim(),
        dir.to_str().unwrap(),
        "the folder that was meant"
    );
    let (ok, said) = cli.with_envrc(&dir.join("in"), &["run", "--profile", "hand", "where"]);
    assert!(ok, "{said}");
    fs::remove_dir(passing(&there)).expect("the same walls from a subfolder");
    let (ok, said) = cli.with_envrc(&cli.world.home, &["run", "where"]);
    assert!(!ok && said.contains("is confined"), "{said}");
    config("off");
    assert!(!which());
}

/// Its own list, or another profile's hooks, would let Claude out of its walls.
#[test]
fn what_would_let_claude_out_is_not_given_to_edit() {
    let cli = Cli::new();
    let work = cli.made("work");
    cli.by_hand();
    for dir in ["projects/lab", ".claude-hand/skills", ".config/other"] {
        cli.dir(dir);
    }
    cli.world.write(".claude-other/.claude.json", "{}");
    let give = |profile: &str, dir: &str| {
        let args = ["config", "--profile", profile, "allow-edit", dir];
        cli.run("aside", &args)
    };
    let config = "~/.config/envai";
    for (dir, door) in [
        ("~/.config", config),
        (config, config),
        ("~/.config/envai/profiles", config),
        ("~/.claude-hand", "~/.claude-hand"),
        ("~/.claude-hand/skills", "~/.claude-hand"),
        ("~/projects,~/.claude-other", "~/.claude-other"),
    ] {
        let (ok, said) = give("work", dir);
        assert!(!ok && said.contains("let itself out"), "{dir} {said}");
        assert!(said.contains(door), "{dir} {said}");
    }
    let registry = cli.registry();
    let kept = &registry.record(&work).unwrap().config.allow_edit;
    assert!(kept.is_empty(), "nothing is kept of a refused list");
    for (profile, dir) in [
        ("work", "~/projects"),
        ("work", "~/.config/other"),
        ("work", "none"),
    ] {
        let (ok, said) = give(profile, dir);
        assert!(ok, "{profile} {dir} {said}");
    }
    let (ok, said) = give("hand", "~/.claude-hand/skills");
    assert!(!ok && said.contains("let itself out"), "its own: {said}");
    let (ok, said) = cli.run("aside", &["config", "--profile", "work", "confine", "on"]);
    assert!(ok, "{said}");
}

#[test]
fn a_confined_claude_does_not_start_where_it_could_let_itself_out() {
    let cli = Cli::new();
    cli.made("client");
    cli.run("w", &["config", "--profile", "client", "confine", "on"]);
    for dir in [".config", ".claude/skills", "w/.git"] {
        let (ok, said) = cli.run(dir, &["run", "--profile", "client", "where"]);
        assert!(!ok && said.contains("client is confined"), "{dir} {said}");
        assert!(said.contains("let itself out"), "{dir} {said}");
    }
    cli.run("w", &["config", "--profile", "client", "confine", "off"]);
    let (ok, said) = cli.run(".config", &["run", "--profile", "client", "where"]);
    assert!(ok, "{said}");
}

/// The folder was an ordinary one when it was given.
#[test]
fn a_profile_that_came_into_a_folder_later_is_seen_at_the_start() {
    let cli = Cli::new();
    let client = cli.made("client");
    cli.dir("projects");
    let config = |key: &str, value: &str| {
        let args = ["config", "--profile", "client", key, value];
        assert!(cli.run("w", &args).0, "{key} {value}");
    };
    let start = || cli.run("w", &["run", "--profile", "client", "where"]);
    config("allow-edit", "~/projects");
    config("confine", "on");
    assert!(start().0);
    let world = &cli.world;
    let late = Nest::on_profile(&cli.dir("w"), &cli.dir("projects/late"), &world.paths);
    cli.shared(late.profile(), "late");
    let (ok, said) = start();
    assert!(
        !ok && said.contains("could change ~/projects/late"),
        "{said}"
    );
    assert!(said.contains("--profile client allow-edit"), "{said}");
    config("channel", "2.1.330");
    config("allow-edit", "none");
    assert!(start().0);
    let there = Nest::on_profile(&cli.dir("w"), &client.profile(), &world.paths);
    fs::remove_dir(passing(&there)).expect("its place in /tmp");
}

#[test]
fn a_group_is_made_shown_replaced_and_removed() {
    let cli = Cli::new();
    let nest = cli.made("client");
    for dir in ["api", "web", "docs", "w"] {
        cli.dir(dir);
    }
    let group = |args: &[&str]| {
        let all = [&["group", "--profile", "client"], args].concat();
        cli.run("w", &all)
    };
    let ok = |args: &[&str], said: &str| assert_eq!(group(args), (true, said.into()), "{args:?}");
    let no = |args: &[&str], why: &str| {
        let (ok, said) = group(args);
        assert!(!ok && said.contains(why), "{args:?} {said}");
    };
    ok(
        &[],
        "No groups yet. Make one: envai group <name> <folders>\n",
    );
    no(
        &["back"],
        "there is no group 'back'. Make it: envai group back <folders>",
    );
    no(&["back", "--remove"], "there is no group 'back'");
    no(
        &["back", "--read", "~/docs"],
        "a group needs a folder to edit",
    );
    no(&["back", "~/gone"], "there is no folder ~/gone");
    no(&["a b", "~/api"], "'a b' is not one");
    no(&["back", "~/api", "--remove"], "cannot be used with");
    ok(
        &["back", "~/api", "--read", "~/docs"],
        "back: ~/api; to read ~/docs\nIt counts once confine is on\n",
    );
    let held = ["config", "--profile", "client", "sandbox-commands", "on"];
    assert!(cli.run("w", &held).0);
    ok(
        &["back", "~/api", "--read", "~/docs"],
        "back: ~/api; to read ~/docs\n",
    );
    assert!(
        cli.run("w", &["config", "--profile", "client", "confine", "on"])
            .0
    );
    ok(&["back", "~/api", "../web"], "back: ~/api, ~/web\n");
    ok(&["docs", "~/docs"], "docs: ~/docs\n");
    ok(&[], "back: ~/api, ~/web\ndocs: ~/docs\n");
    ok(&["back"], "back: ~/api, ~/web\n");
    let (_, all) = cli.run("w", &["config", "--profile", "client"]);
    assert!(all.contains("  group back: ~/api, ~/web\n"), "{all}");
    let (_, status) = cli.run("w", &["status", "client"]);
    let facts = "Groups    back: ~/api, ~/web\n";
    assert!(status.contains(facts), "{status}");
    let (_, why) = cli.run("api", &["why", "--profile", "client", "~/web"]);
    assert!(why.contains("may change it: ~/web, in group back"), "{why}");
    ok(
        &["back", "--remove"],
        "The group back is gone, its folders stay\n",
    );
    ok(&[], "docs: ~/docs\n");
    let there = Nest::on_profile(&cli.dir("w"), &nest.profile(), &cli.world.paths);
    fs::remove_dir(passing(&there)).expect("the login was asked about");
}

/// The doors are watched in a group as well, and where it counts.
#[test]
fn a_group_opens_no_door() {
    let cli = Cli::new();
    let nest = cli.made("client");
    for dir in ["projects", "api", "w"] {
        cli.dir(dir);
    }
    let client = |dir: &str, args: &[&str]| {
        let all = [&[args[0], "--profile", "client"], &args[1..]].concat();
        cli.run(dir, &all)
    };
    let (ok, said) = client("w", &["group", "back", "~/api", "~/.config"]);
    assert!(!ok && said.contains("let itself out"), "{said}");
    assert!(client("w", &["group"]).1.contains("No groups yet"));
    assert!(client("w", &["group", "back", "~/projects", "~/api"]).0);
    assert!(client("w", &["config", "confine", "on"]).0);
    assert!(client("api", &["run", "where"]).0);
    let late = Nest::on_profile(&cli.dir("w"), &cli.dir("projects/late"), &cli.world.paths);
    cli.shared(late.profile(), "late");
    let (ok, said) = client("api", &["run", "where"]);
    assert!(
        !ok && said.contains("could change ~/projects/late"),
        "{said}"
    );
    assert!(said.contains("envai group --profile client back"), "{said}");
    assert!(client("w", &["run", "where"]).0, "it does not count there");
    for dir in ["api", "w"] {
        let there = Nest::on_profile(&cli.dir(dir), &nest.profile(), &cli.world.paths);
        fs::remove_dir(passing(&there)).expect("its place in /tmp");
    }
}

/// A profile in an `.envai` is shut wherever it lies, so its folder may be
/// given.
#[test]
fn a_folder_with_a_login_of_its_own_can_be_given_to_edit() {
    let cli = Cli::new();
    cli.made("work");
    let root = cli.nest.root().to_path_buf();
    assert!(cli.nest.profile().starts_with(&root));
    let dir = root.to_str().unwrap();
    let (ok, said) = cli.run("aside", &["config", "--profile", "work", "allow-edit", dir]);
    assert!(ok, "{said}");
}

#[test]
fn a_list_of_a_newer_envai_is_not_gone_on_without() {
    let cli = Cli::new();
    cli.made("client");
    let file = cli.world.paths.registry_file();
    let list = fs::read_to_string(&file).unwrap();
    for (known, unknown) in [
        ("{", "{\"sets\": {},"),
        ("\"config\": {", "\"walls\": true, \"config\": {"),
        ("\"config\": {", "\"config\": {\"allow_all\": true,"),
    ] {
        fs::write(&file, list.replacen(known, unknown, 1)).unwrap();
        for args in [&["ls"][..], &["run", "--profile", "client", "where"]] {
            let (ok, said) = cli.run("w", args);
            assert!(!ok && said.contains("envai upgrade"), "{unknown} {said}");
        }
    }
    fs::write(&file, &list[..list.len() - 2]).unwrap();
    let (ok, said) = cli.run("w", &["ls"]);
    assert!(!ok && said.contains("not readable"), "{said}");
    fs::write(&file, &list).unwrap();
    assert!(cli.run("w", &["ls"]).0);
}

/// Gemini's profiles were let go: a list that names them is read without
/// them, and an agent nobody ever knew still reads as said by a newer envai.
#[test]
fn a_list_naming_a_retired_agent_is_read_without_it() {
    let world = World::new();
    let file = world.paths.registry_file();
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    let store = RegistryStore::new(file.clone());
    let written = serde_json::json!({
        "nests": {"/n1": {"agent": "gemini"}, "/n2": {}},
        "profiles": {"/p1": {"agent": "gemini"}, "/p2": {"agent": "codex"}},
        "agents": {"gemini": {"default": "/p1"}, "codex": {"default": "/p2"}},
    });
    fs::write(&file, written.to_string()).unwrap();
    let read = store.load().unwrap();
    let keys = |map: Vec<&PathBuf>| map.into_iter().cloned().collect::<Vec<_>>();
    assert_eq!(keys(read.nests.keys().collect()), [PathBuf::from("/n2")]);
    assert_eq!(keys(read.profiles.keys().collect()), [PathBuf::from("/p2")]);
    assert_eq!(read.agents.len(), 1);
    for unknown in [
        r#"{"profiles": {"/p": {"agent": "aider"}}}"#,
        r#"{"profiles": {"/p": {"agent": 5}}}"#,
        r#"{"agents": {"aider": {}}}"#,
    ] {
        fs::write(&file, unknown).unwrap();
        let said = format!("{:#}", store.load().unwrap_err());
        assert!(said.contains("envai upgrade"), "{unknown}: {said}");
    }
    for shapeless in ["null", "\"gemini\""] {
        fs::write(&file, shapeless).unwrap();
        assert!(store.load().is_err(), "{shapeless}");
    }
    fs::write(&file, "[]").unwrap();
    let _read_as_serde_reads_it = store.load();
}

/// What a script reads stays what it was, and nobody is told who asked not to.
#[test]
fn a_newer_envai_is_named_beside_the_list() {
    let cli = Cli::new();
    let list = |silent: bool, args: &[&str]| {
        let mut command = cli.command(&cli.dir("w"), args);
        if silent {
            command.env("ENVAI_NO_UPDATE_CHECK", "1");
        }
        let output = command.output().unwrap();
        let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
        (text(&output.stdout), text(&output.stderr))
    };
    assert!(list(false, &["ls"]).1.is_empty());
    let newest = |version: &str| {
        let cache = &cli.world.paths.cache_dir;
        fs::create_dir_all(cache).unwrap();
        fs::write(cache.join("newest"), version).unwrap();
    };
    newest("99.0.0");
    let (out, err) = list(false, &["ls"]);
    assert!(err.contains("envai 99.0.0 is out: envai upgrade"), "{err}");
    assert!(!out.contains("99.0.0"));
    assert!(list(true, &["ls"]).1.is_empty());
    assert!(list(false, &["ls", "--json"]).1.is_empty());
    newest(env!("CARGO_PKG_VERSION"));
    assert!(list(false, &["ls"]).1.is_empty());
    let (ok, said) = cli.run("w", &["upgrade"]);
    assert!(
        !ok && said.contains("cannot reach https://gitlab.com"),
        "{said}"
    );
}

#[test]
fn only_a_server_the_profile_has_can_be_named() {
    let cli = Cli::new();
    let client = cli.made("client");
    let config = |value: &str| cli.run("w", &["config", "--profile", "client", "allow-mcp", value]);
    let (ok, said) = config("git");
    assert!(
        !ok && said.contains("no MCP server git") && said.contains("has none"),
        "{said}"
    );
    let account = r#"{"mcpServers": {"git": {"command": "x"}, "db": {"command": "y"}}}"#;
    fs::write(client.profile().join(".claude.json"), account).unwrap();
    let (ok, said) = config("git,gone");
    assert!(
        !ok && said.contains("server gone") && said.contains("has db, git"),
        "{said}"
    );
    for value in ["git", "git,db", "none", "any"] {
        let (ok, said) = config(value);
        assert!(ok, "{said}");
    }
    assert!(config("git").0);
    let confine = |value: &str| cli.run("w", &["config", "--profile", "client", "confine", value]);
    fs::write(client.profile().join(".claude.json"), "{}").unwrap();
    assert!(confine("on").0, "what was named before is in nobody's way");
    let (ok, said) = cli.run("w", &["run", "--profile", "client", "where"]);
    assert!(ok && said.contains("no MCP server git"), "{said}");
    let there = Nest::on_profile(&cli.dir("w"), &client.profile(), &cli.world.paths);
    fs::remove_dir(passing(&there)).expect("its place in /tmp");
}

#[test]
fn why_says_what_a_confined_claude_may_and_what_decides() {
    let cli = Cli::new();
    cli.made("work");
    for dir in ["app/sub", "api", "docs"] {
        cli.dir(dir);
    }
    let app = |args: &[&str]| cli.run("app", args);
    assert!(app(&["use", "work"]).0);
    let (_, open) = app(&["why", "x"]);
    assert!(open.contains("work is not confined"), "{open}");
    for (key, value) in [
        ("confine", "on"),
        ("allow-edit", "~/api"),
        ("allow-read", "~/docs"),
    ] {
        assert!(app(&["config", key, value]).0);
    }
    for (path, expected) in [
        (
            "new/file",
            "~/app/new/file  work in ~/app
  ✓ Claude's tools may read it: the folder it starts in
  ✓ Claude's tools may change it: the folder it starts in
  ✓ its commands may read it: the folder it starts in
  ✓ its commands may change it: the folder it starts in
",
        ),
        (
            "~/api/.git/hooks",
            "~/api/.git/hooks  work in ~/app
  ✓ Claude's tools may read it: allow-edit ~/api
  ✗ Claude's tools may not change it: git, editors or Claude start it later, without the limits
  ✓ its commands may read it: allow-edit ~/api
  ✗ its commands may not change it: git, editors or Claude start it later, without the limits
",
        ),
        (
            "../docs",
            "~/docs  work in ~/app
  ✓ Claude's tools may read it: allow-read ~/docs
  ✗ Claude's tools may not change it: allow-read ~/docs
  ✓ its commands may read it: allow-read ~/docs
  ✗ its commands may not change it: allow-read ~/docs
",
        ),
        (
            "~/.ssh/id",
            "~/.ssh/id  work in ~/app
  ✗ Claude's tools may not read it: outside the folders it works in
  ✗ its commands may not read it: your home is shut
  A folder is opened by allow-read or allow-edit, or by a group
",
        ),
    ] {
        assert_eq!(app(&["why", path]), (true, expected.into()));
    }
    let (_, elsewhere) = cli.run("docs", &["why", "--profile", "work", "~/app"]);
    assert!(
        elsewhere.starts_with("~/app  work in ~/docs\n"),
        "{elsewhere}"
    );
    let (_, deeper) = cli.run("app/sub", &["why", ".."]);
    assert!(deeper.starts_with("~/app  work in ~/app/sub\n"), "{deeper}");
    assert!(deeper.contains("may not read it: outside the folders"));
    let (_, usual) = cli.run("docs", &["why", "--profile", "main", "."]);
    assert!(
        usual.contains("your usual Claude is not confined"),
        "{usual}"
    );
}

/// With no profile named, `why` answers for the Claude `envai current`
/// names: in a folder nobody chose one for, the usual Claude.
#[test]
fn why_with_no_profile_named_answers_for_the_claude_that_starts_here() {
    let cli = Cli::new();
    cli.made("work");
    cli.by_hand();
    cli.dir("aside");
    let (ok, unmapped) = cli.run("aside", &["why", "x"]);
    assert!(
        ok && unmapped.contains("your usual Claude is not confined"),
        "the usual Claude starts here: {unmapped}"
    );
    assert!(cli.run("app", &["use", "work"]).0);
    assert!(cli.run("app", &["config", "confine", "on"]).0);
    let (ok, mapped) = cli.run("app", &["why", "x"]);
    assert!(
        ok && mapped.starts_with("~/app/x  work in ~/app\n"),
        "{mapped}"
    );
    let (ok, named) = cli.run("aside", &["why", "--profile", "work", "~/app"]);
    assert!(
        ok && named.starts_with("~/app  work in ~/aside\n"),
        "{named}"
    );
    let (ok, terminal) = cli.with_envrc(&cli.dir("aside"), &["why", "x"]);
    assert!(
        ok && terminal.contains("hand is not confined"),
        "the terminal's profile, not the usual one: {terminal}"
    );
}

/// A folder may be named through a link, and there may be nothing yet.
#[test]
fn why_speaks_of_the_real_place() {
    let cli = Cli::new();
    cli.made("work");
    cli.dir("app");
    cli.dir("far/inside");
    std::os::unix::fs::symlink(cli.dir("far"), cli.dir("app").join("near")).unwrap();
    assert!(cli.run("app", &["use", "work"]).0);
    assert!(cli.run("app", &["config", "confine", "on"]).0);
    for (path, shown) in [
        ("near/inside", "~/far/inside"),
        ("near/new/one", "~/far/new/one"),
        ("no/new/one", "~/app/no/new/one"),
    ] {
        let (_, said) = cli.run("app", &["why", path]);
        assert!(said.starts_with(&format!("{shown}  ")), "{said}");
    }
}

/// A home with VS Code and its extension in it.
fn with_vscode(cli: &Cli) -> PathBuf {
    cli.dir(".vscode/extensions/anthropic.claude-code-2.1.330");
    let settings = cli
        .world
        .paths
        .places
        .settings
        .join("Code/User/settings.json");
    let settings = cli.world.under_home(&settings);
    cli.world.write(&settings, "{\n  \"x\": 1 // mine\n}\n")
}

const WRAPPER: &str = ".config/envai/ide/claude";

#[test]
fn an_ide_is_set_up_once_and_let_go_again() {
    let cli = Cli::new();
    cli.made("client");
    let ide = |args: &[&str]| cli.run("w", &[&["ide"], args].concat());
    let (ok, none) = ide(&[]);
    assert!(ok && none.starts_with("No IDE with Claude in it was found"));
    assert!(!cli.world.home.join(".config/envai/ide").exists());
    let settings = with_vscode(&cli);
    let before = fs::read_to_string(&settings).unwrap();
    let (_, told) = cli.run("w", &["use", "client"]);
    let hint = "VS Code starts its own Claude until you run envai ide";
    assert!(told.contains(hint), "{told}");
    let wrapper = cli.world.home.join(WRAPPER);
    let now = "VS Code  now starts the Claude of the folder it has open. Reload its window\n";
    assert_eq!(ide(&[]), (true, now.into()));
    let line = format!(
        "{{\n  \"claudeCode.claudeProcessWrapper\": {wrapper:?},\n  \"x\": 1 // mine\n}}\n"
    );
    assert_eq!(fs::read_to_string(&settings).unwrap(), line);
    let (_, told) = cli.run("w", &["use", "client"]);
    assert!(!told.contains("envai ide"), "{told}");
    fs::write(&wrapper, "old").unwrap();
    let stays = "VS Code  starts the Claude of the folder it has open\n";
    assert_eq!(ide(&[]), (true, stays.into()));
    let script = fs::read_to_string(&wrapper).unwrap();
    assert!(script.starts_with("#!/bin/sh"), "renewed: {script}");
    let back = "VS Code  starts its own Claude again\n";
    assert_eq!(ide(&["--undo"]), (true, back.into()));
    assert_eq!(fs::read_to_string(&settings).unwrap(), before);
    let nothing = "VS Code  was not set up\n";
    assert_eq!(ide(&["--undo"]), (true, nothing.into()));
    for (text, said) in [
        (
            "{\"claudeCode.claudeProcessWrapper\": \"/x\"}",
            "VS Code  was told to start /x, and is left as it is\n",
        ),
        (
            "{oops",
            "VS Code  is left as it is: it is not one JSON object\n",
        ),
    ] {
        for args in [&[][..], &["--undo"]] {
            fs::write(&settings, text).unwrap();
            assert_eq!(ide(args), (true, said.into()));
            assert_eq!(fs::read_to_string(&settings).unwrap(), text);
        }
    }
    fs::write(&settings, "{}").unwrap();
    fs::set_permissions(
        settings.parent().unwrap(),
        fs::Permissions::from_mode(0o500),
    )
    .unwrap();
    let (ok, said) = ide(&[]);
    fs::set_permissions(
        settings.parent().unwrap(),
        fs::Permissions::from_mode(0o700),
    )
    .unwrap();
    assert!(
        ok && said.starts_with("VS Code  was not set up: cannot write"),
        "{said}"
    );
}

/// What an editor does: it starts the program it was told, names its own
/// Claude first, and speaks of itself in variables.
#[test]
fn an_editor_gets_the_claude_of_its_folder() {
    let cli = Cli::new();
    cli.usual();
    let nest = cli.made("client");
    with_vscode(&cli);
    cli.dir("w");
    assert!(cli.run("w", &["ide"]).0);
    let own = cli.world.write(
        "ext/own",
        "#!/bin/sh\necho \"own on ${CLAUDE_CONFIG_DIR-nothing}: $*\"\n",
    );
    fs::set_permissions(&own, fs::Permissions::from_mode(0o755)).unwrap();
    let start = |args: &[&str], profile: Option<&Path>| {
        let mut editor = Command::new(cli.world.home.join(WRAPPER));
        let home = cli.world.home.to_str().unwrap();
        editor.args(args).current_dir(cli.dir("w")).env_clear();
        editor.env("PATH", "/usr/bin:/bin").env("HOME", home);
        editor.envs(profile.map(|profile| ("CLAUDE_CONFIG_DIR", profile)));
        editor.stdin(Stdio::null());
        said(&fresh(&mut editor))
    };
    let own = own.to_str().unwrap();
    let as_it_is = (true, "own on nothing: -p hi\n".to_owned());
    assert_eq!(
        start(&[own, "-p", "hi"], None),
        as_it_is,
        "nothing was told here"
    );
    let by_hand = cli.by_hand().profile();
    let hands = format!("own on {}: hi\n", by_hand.display());
    assert_eq!(start(&[own, "hi"], Some(&by_hand)), (true, hands));
    assert!(cli.run("w", &["use", "main"]).0);
    assert_eq!(
        start(&[own, "-p", "hi"], None),
        as_it_is,
        "main is the editor's own"
    );
    assert_eq!(start(&[own, "-p", "hi"], Some(&by_hand)), as_it_is);
    assert!(cli.run("w", &["use", "client"]).0);
    let client = |said: &str| (true, format!("{said}\n"));
    let home = nest.profile();
    assert_eq!(start(&[own, "where"], None), client(home.to_str().unwrap()));
    assert_eq!(start(&["where"], None), client(home.to_str().unwrap()));
    assert_eq!(
        start(&[own, "-p", "a b"], None),
        client("claude ran: -p a b")
    );
    assert!(!start(&[own, "fail"], None).0);
    fs::write(cli.world.paths.registry_file(), "{").unwrap();
    let (ok, said) = start(&[own, "hi"], None);
    assert!(!ok && !said.contains("own on"), "no guess: {said}");
    let wrapper = cli.world.home.join(WRAPPER);
    let gone = fs::read_to_string(&wrapper)
        .unwrap()
        .replace("/envai'", "/gone'");
    fs::write(&wrapper, gone).unwrap();
    assert_eq!(start(&[own, "-p", "hi"], None), as_it_is, "without envai");
}

#[test]
fn only_an_editor_tells_claude_what_started_it() {
    let cli = Cli::new();
    let nest = cli.made("client");
    cli.store()
        .update(|r| {
            let record = r.profiles.get_mut(&nest.profile()).unwrap();
            *record = cli.world.install(&nest, "#!/bin/sh\nenv\n");
            record.config.channel = "2.1.330".parse().unwrap();
            Ok(())
        })
        .unwrap();
    assert!(cli.run("w", &["use", "client"]).0);
    let env = |args: &[&str]| {
        let mut command = cli.command(&cli.dir("w"), args);
        for name in [
            "CLAUDE_CODE_ENTRYPOINT",
            "CLAUDE_AGENT_SDK_VERSION",
            "CLAUDE_CODE_SSE_PORT",
            "ANTHROPIC_API_KEY",
            "CLAUDECODE",
        ] {
            command.env(name, "7");
        }
        said(&command.output().unwrap()).1
    };
    for (args, told) in [
        (&["run", "--ide", "--", "x"][..], true),
        (&["run", "--", "x"], false),
    ] {
        let env = env(args);
        assert!(env.contains("CLAUDE_CODE_SSE_PORT=7"), "{env}");
        assert_eq!(env.contains("CLAUDE_CODE_ENTRYPOINT=7"), told, "{env}");
        assert_eq!(env.contains("CLAUDE_AGENT_SDK_VERSION=7"), told, "{env}");
        assert!(
            !env.contains("ANTHROPIC_API_KEY") && !env.contains("CLAUDECODE="),
            "{env}"
        );
    }
    let kept = cli.registry().profiles[&nest.profile()]
        .config
        .env_keep
        .clone();
    assert!(kept.is_empty(), "it is for this start alone");
}

#[test]
fn envai_is_not_replaced_from_inside_the_walls() {
    let cli = Cli::new();
    let upgrade = |walls: bool| {
        let mut command = cli.command(&cli.world.root(), &["upgrade"]);
        command.envs(walls.then_some(("SANDBOX_RUNTIME", "1")));
        said(&command.output().unwrap())
    };
    let (ok, walled) = upgrade(true);
    assert!(
        !ok && walled.contains("in a terminal of your own"),
        "{walled}"
    );
    let (ok, open) = upgrade(false);
    assert!(
        !ok && open.contains("cannot reach"),
        "there is no network: {open}"
    );
}

/// gh as envai starts it: what it was asked, with which login folder, and
/// whether a token of the shell reached it.
const GH: &str = r#"#!/bin/sh
echo "$* | $GH_CONFIG_DIR | ${GH_TOKEN-no token}" >> "$HOME/gh-calls"
[ -f "$HOME/gh-refuses" ] && exit 1
case "$1 $2" in
  "auth login") printf 'github.com:\n    user: octo\n' > "$GH_CONFIG_DIR/hosts.yml" ;;
esac
"#;

#[test]
fn github_gives_the_profile_a_login_of_its_own() {
    let cli = Cli::new();
    let gh_calls = || fs::read_to_string(cli.world.home.join("gh-calls")).unwrap_or_default();
    let with_token = |args: &[&str]| {
        said(
            &cli.command(cli.nest.root(), args)
                .env("GH_TOKEN", "personal")
                .output()
                .unwrap(),
        )
    };
    let (done, words) = with_token(&["github"]);
    assert!(
        !done && words.contains("cannot run gh. Install it: brew install gh"),
        "{words}"
    );
    cli.usual();
    let gh = cli.world.write("usual/gh", GH);
    fs::set_permissions(gh, fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(cli.world.home.join("gh-refuses"), "").unwrap();
    let (done, words) = with_token(&["github"]);
    assert!(
        !done && words.contains("gh did not sign in. Try again with envai github"),
        "{words}"
    );
    assert!(!cli.ok(&["status"]).contains("GitHub"));
    fs::remove_file(cli.world.home.join("gh-refuses")).unwrap();
    let (done, words) = with_token(&["github"]);
    assert!(
        done && words.contains("GitHub signed in as octo for"),
        "{words}"
    );
    assert!(
        words.contains("only its Claude uses it") && !words.contains("allow-net"),
        "{words}"
    );
    let dir = envai::core::github::dir(&cli.nest).display().to_string();
    let login =
        "auth login --hostname github.com --git-protocol ssh --skip-ssh-key --insecure-storage";
    let protocol = "config set git_protocol https --host github.com";
    for step in [login, protocol] {
        assert!(
            gh_calls().contains(&format!("{step} | {dir} | no token\n")),
            "{step}\n{}",
            gh_calls()
        );
    }
    let mode = fs::metadata(&dir).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o700);
    assert!(
        cli.ok(&["status"])
            .contains("GitHub    octo, only this profile's")
    );
    cli.ok(&["config", "allow-net", "registry.npmjs.org,*.github.com"]);
    let words = cli.ok(&["github"]);
    assert!(
        words.contains("A confined session reaches GitHub once allow-net has github.com\n"),
        "{words}"
    );
    let words = cli.ok(&["github", "--logout"]);
    assert!(
        words.contains("forgot its GitHub login. It stays valid on GitHub"),
        "{words}"
    );
    assert!(!Path::new(&dir).exists());
    assert!(
        cli.ok(&["github", "--logout"])
            .contains("has no GitHub login of its own")
    );
}

/// The whole way: a start of a confined profile makes the copies, one
/// without the setting takes them away, and neither is kept from starting.
#[test]
fn a_confined_start_copies_the_folders_earlier_sessions_where_it_was_told_to() {
    let cli = Cli::new();
    let nest = cli.made("client");
    let here = cli.dir("w");
    let there = Nest::on_profile(&here, &nest.profile(), &cli.world.paths);
    let slug = envai::core::talks::slug(&here);
    let kept = nest.profile().join("projects").join(slug);
    fs::create_dir_all(&kept).unwrap();
    let line = serde_json::json!({"type": "user", "cwd": here,
        "timestamp": "2026-12-03T10:00:00Z",
        "message": {"role": "user", "content": "why does the invoice round twice"}});
    fs::write(kept.join("1a2b3c4d.jsonl"), format!("{line}\n")).unwrap();
    let place = envai::core::recall::earlier::place(&cli.world.paths, &here, &nest.profile());
    let config = |key: &str, value: &str| {
        let args = ["config", "--profile", "client", key, value];
        assert!(cli.run("w", &args).0, "{key} {value}");
    };
    let start = || cli.run("w", &["run", "--profile", "client", "where"]);
    config("allow-recall", "on");
    assert!(start().0 && !place.exists(), "no walls, no copies");
    config("confine", "on");
    let (ok, said) = start();
    assert!(ok && !said.contains("were not copied"), "{said}");
    let copy = fs::read_to_string(place.join("1a2b3c4d.md")).unwrap();
    assert!(copy.contains("the invoice round twice"), "{copy}");

    fs::remove_dir_all(&place).unwrap();
    fs::write(&place, "in the way").unwrap();
    let (ok, said) = start();
    assert!(
        ok && said.contains("were not copied for this one"),
        "{said}"
    );
    fs::remove_file(&place).unwrap();
    assert!(start().0 && place.exists());
    config("allow-recall", "off");
    assert!(start().0 && !place.exists());
    let _ = fs::remove_dir(passing(&there));
}
