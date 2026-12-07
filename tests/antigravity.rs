//! Antigravity's CLI, `agy`: its usual profile alone, its login in one
//! Keychain entry, its servers outside its own folder, found where its
//! installer puts it.

mod support;

use std::ffi::OsStr;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::str::FromStr;
use std::sync::Mutex;

use envai::core::agent::{AgentKind, Home, McpHost, Outside};
use envai::core::antigravity::{Antigravity, signed_in_with};
use envai::core::identity::{Login, Logins};
use support::*;

/// Says what it was asked and where.
const FAKE_AGY: &str = r#"#!/bin/sh
echo "$(pwd)|$*" >> "$HOME/calls"
echo "${ENVAI_PROFILE-unset}" > "$HOME/told"
"#;

#[derive(Default)]
struct FakeLogins {
    held: bool,
    asked: Mutex<Vec<String>>,
}

impl Logins for FakeLogins {
    fn find(&self, service: &str, account: Option<&str>) -> Login {
        let name = format!("{service}/{}", account.unwrap_or("-"));
        self.asked.lock().unwrap().push(name);
        match self.held {
            true => Login::Held,
            false => Login::Absent,
        }
    }
}

#[test]
fn it_has_its_usual_profile_alone_where_it_keeps_everything() {
    let world = World::new();
    let home = &world.home;
    let usual = home.join(".gemini/antigravity-cli");
    assert_eq!(Antigravity.command(), "agy");
    assert_eq!(Antigravity.title(), "Antigravity");
    assert!(!Antigravity.is_managed());
    assert_eq!(Antigravity.home_var(), None, "nothing moves it");
    assert_eq!(Antigravity.beside(), None, "no profile beside it");
    assert_eq!(Antigravity.usual_profile(home), usual);
    assert_eq!(Antigravity.usual_name(), "antigravity");
    assert_eq!(Antigravity.keychain_name(), "gemini");
    assert!(!Antigravity.has_usual(home), "never ran");
    world.write(".gemini/settings.json", "{}");
    assert!(
        !Antigravity.has_usual(home),
        "Gemini CLI's settings are not its"
    );
    for mark in [
        "settings.json",
        "installation_id",
        "history.jsonl",
        "conversations/a",
    ] {
        let _ = fs::remove_dir_all(&usual);
        world.write(&format!(".gemini/antigravity-cli/{mark}"), "");
        assert!(Antigravity.has_usual(home), "{mark}");
    }
}

#[test]
fn its_login_is_one_keychain_entry_and_never_read() {
    let world = World::new();
    for held in [false, true] {
        let logins = FakeLogins {
            held,
            ..Default::default()
        };
        let profile = world.home.join(".gemini/antigravity-cli");
        let identity = AgentKind::Antigravity
            .agent()
            .identity(&profile, &world.home, &logins);
        assert_eq!(identity.signed_in(), held);
        assert_eq!(identity.email, None, "who is written only in the login");
        assert_eq!(*logins.asked.lock().unwrap(), ["gemini/antigravity"]);
    }
    assert_eq!(
        signed_in_with(Login::Held).as_deref(),
        Some("Google account")
    );
    assert_eq!(signed_in_with(Login::Absent), None);
    assert_eq!(signed_in_with(Login::Unseen), None);
}

/// Since 1.5 the login is a file of its folder: one with something in it is
/// a login and the Keychain is not asked; an empty one or a folder of that
/// name is not, and the Keychain entry of earlier versions still counts.
#[test]
fn its_login_is_a_token_file_since_1_5_and_never_read() {
    let world = World::new();
    let profile = world.home.join(".gemini/antigravity-cli");
    let token = profile.join("antigravity-oauth-token");
    let asked = |held: bool| {
        let logins = FakeLogins {
            held,
            ..Default::default()
        };
        let identity = AgentKind::Antigravity
            .agent()
            .identity(&profile, &world.home, &logins);
        let asked = logins.asked.lock().unwrap().len();
        (identity.signed_in(), asked)
    };
    world.write(".gemini/antigravity-cli/antigravity-oauth-token", "secret");
    assert_eq!(asked(false), (true, 0), "the file alone");
    assert_eq!(
        Antigravity
            .how_signed_in(&profile, &world.home)
            .unwrap()
            .as_deref(),
        Some("Google account")
    );
    fs::write(&token, "").unwrap();
    assert_eq!(asked(false), (false, 1), "an empty file is no login");
    assert_eq!(asked(true), (true, 1), "the Keychain of before 1.5");
    fs::remove_file(&token).unwrap();
    fs::create_dir(&token).unwrap();
    assert_eq!(
        asked(false),
        (false, 1),
        "a folder of that name is no login"
    );
}

#[test]
fn envai_signs_in_and_out_only_where_the_agent_lets_it() {
    assert!(AgentKind::Codex.signs_in().is_some());
    assert!(AgentKind::Antigravity.signs_in().is_none());
    assert!(AgentKind::Claude.signs_in().is_none(), "Claude is managed");
    assert!(AgentKind::Antigravity.outside().is_some());
}

#[test]
fn it_is_named_by_its_command_or_its_title() {
    for name in ["agy", "antigravity"] {
        assert_eq!(AgentKind::from_str(name).unwrap(), AgentKind::Antigravity);
    }
    for name in ["Antigravity", "gemini"] {
        let refused = AgentKind::from_str(name).unwrap_err().to_string();
        assert_eq!(
            refused,
            format!("there is no agent '{name}'. Agents: claude, codex, agy")
        );
    }
}

#[test]
fn its_servers_are_added_by_its_own_command_for_every_folder() {
    let command = ["/a b/codeglance".to_owned(), "serve".to_owned()];
    assert_eq!(
        Antigravity.add_server("codeglance", &command),
        ["mcp", "add", "codeglance", "--", "/a b/codeglance", "serve"]
    );
    assert_eq!(
        Antigravity.remove_server("codeglance"),
        ["mcp", "remove", "codeglance"]
    );
}

#[test]
fn it_starts_the_program_it_is_given_where_it_is_asked() {
    let world = World::new();
    let started = Antigravity.started(OsStr::new("/x/agy"), None, &world.home);
    assert_eq!(started.get_program(), "/x/agy");
    assert_eq!(started.get_current_dir(), Some(world.home.as_path()));
    assert_eq!(started.get_args().count(), 0);
}

struct Cli {
    world: World,
}

impl Cli {
    /// Antigravity ran once and its installer put `agy` in `~/.local/bin`,
    /// which the terminal does not have on `PATH` yet.
    fn new() -> Self {
        let world = World::new();
        world.write(".gemini/antigravity-cli/settings.json", "{}");
        let agy = world.write(".local/bin/agy", FAKE_AGY);
        fs::set_permissions(agy, fs::Permissions::from_mode(0o755)).unwrap();
        fs::create_dir_all(world.home.join("app")).unwrap();
        Self { world }
    }

    fn at(&self, cwd: &Path, args: &[&str]) -> Output {
        let home = self.world.home.to_str().unwrap();
        Command::new(env!("CARGO_BIN_EXE_envai"))
            .args(args)
            .current_dir(cwd)
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("TMPDIR", self.world.temp())
            .envs([("SHELL", "/bin/zsh"), ("HOME", home)])
            .env("ENVAI_KEEP_SHELL", "1")
            .env("HTTPS_PROXY", "http://127.0.0.1:9")
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }

    fn fails(&self, args: &[&str]) -> String {
        let output = self.at(&self.app(), args);
        let (went, said) = said(&output);
        assert!(!went, "{args:?}: {said}");
        said
    }

    fn app(&self) -> PathBuf {
        self.world.home.join("app")
    }

    fn calls(&self) -> String {
        let calls = fs::read_to_string(self.world.home.join("calls")).unwrap_or_default();
        let _ = fs::remove_file(self.world.home.join("calls"));
        calls
    }
}

fn said(output: &Output) -> (bool, String) {
    let text = [output.stdout.clone(), output.stderr.clone()].concat();
    (
        output.status.success(),
        String::from_utf8_lossy(&text).into(),
    )
}

#[test]
fn it_starts_from_where_its_installer_put_it() {
    let cli = Cli::new();
    let ran = cli.at(
        &cli.app(),
        &[
            "run",
            "--agent",
            "agy",
            "--profile",
            "antigravity",
            "--",
            "hello",
        ],
    );
    assert!(ran.status.success(), "{}", said(&ran).1);
    let app = fs::canonicalize(cli.app()).unwrap();
    assert_eq!(cli.calls(), format!("{}|hello\n", app.display()));
    assert_eq!(
        fs::read_to_string(cli.world.home.join("told")).unwrap(),
        "antigravity\n",
        "told the name of its profile"
    );
    fs::remove_file(cli.world.home.join(".local/bin/agy")).unwrap();
    let lacking = cli.fails(&["run", "--agent", "agy", "--profile", "antigravity"]);
    assert!(
        lacking.contains(
            "Antigravity is not installed. Install it with: \
             curl -fsSL https://antigravity.google/cli/install.sh | bash"
        ),
        "{lacking}"
    );
}

#[test]
fn no_second_profile_is_made_and_its_login_stays_its_own() {
    let cli = Cli::new();
    let made = cli.fails(&["add", "work", "--agent", "agy", "--no-login"]);
    assert!(
        made.contains("Antigravity keeps one login for the whole computer"),
        "{made}"
    );
    assert!(!cli.world.paths.profiles_dir().join("work").exists());
    for asked in ["login", "logout"] {
        let usual = cli.fails(&[asked, "antigravity"]);
        assert!(
            usual.contains(
                "this is your usual Antigravity. envai leaves it as it is: use agy itself"
            ),
            "{asked}: {usual}"
        );
    }
    assert_eq!(cli.calls(), "", "agy was never started");
}

/// A list written by hand, or by another envai, may still name one: envai
/// does not sign it in or out as if its login were the profile's.
#[test]
fn a_profile_beside_the_usual_one_is_not_signed_in_by_envai() {
    let cli = Cli::new();
    let home = cli.world.paths.profiles_dir().join("x/home");
    fs::create_dir_all(&home).unwrap();
    let list = serde_json::json!({
        "profiles": {home.to_str().unwrap(): {"agent": "antigravity"}},
        "names": {home.to_str().unwrap(): "x"},
    });
    fs::write(cli.world.paths.registry_file(), list.to_string()).unwrap();
    for asked in ["login", "logout"] {
        let refused = cli.fails(&[asked, "x"]);
        assert!(
            refused.contains(
                "Antigravity keeps one login for the whole computer: sign in and out in agy itself"
            ),
            "{asked}: {refused}"
        );
    }
    assert_eq!(cli.calls(), "");
}

/// What places a profile is never set by hand; Antigravity has nothing that
/// does, and its absence frees no name.
#[test]
fn the_variables_that_place_a_profile_are_not_set_by_hand() {
    use envai::core::config::{Key, NestConfig};
    let world = World::new();
    for name in ["CLAUDE_CONFIG_DIR", "CODEX_HOME"] {
        let refused = NestConfig::default()
            .set(Key::Env, &format!("{name}=/x"), &world.home)
            .unwrap_err()
            .to_string();
        assert_eq!(
            refused,
            format!("{name} is set by envai: it is what keeps the login in this folder")
        );
    }
    let mut config = NestConfig::default();
    config
        .set(Key::Env, "GEMINI_CLI_HOME=/x", &world.home)
        .unwrap();
}

#[cfg(target_os = "macos")]
#[test]
fn a_running_antigravity_is_told_in_its_profile_with_its_folder() {
    let cli = Cli::new();
    let held = cli.world.write(".gemini/antigravity-cli/history.jsonl", "");
    let folder = &cli.world.root();
    let _server = Working::on(&held, folder, "agy acp");
    let _working = Working::on(&held, folder, "agy --continue");
    let said = cli.at(&cli.app(), &["list", "--json"]);
    let (went, said) = self::said(&said);
    assert!(went, "{said}");
    let list: serde_json::Value = serde_json::from_str(&said).unwrap();
    let profiles = list.as_array().unwrap();
    let profile = profiles.iter().find(|p| p["name"] == "antigravity");
    let told = profile.unwrap()["running"].as_array().unwrap().clone();
    assert_eq!(told.len(), 1, "its server is nobody at work: {list}");
    assert_eq!(told[0]["folder"], folder.to_str().unwrap());
    assert!(told[0].get("id").is_none(), "{list}");
}

/// One look at the processes asks `ps` once, whichever agents it watches:
/// what starts after the first question is seen only by the next look.
#[cfg(target_os = "macos")]
#[test]
fn one_look_asks_ps_once_for_every_agent() {
    use envai::core::codex::Codex;
    use envai::core::outside_live::{Processes, System};
    let world = World::new();
    let held = world.write("held", "");
    let mine = |system: &System| {
        let numbers: Vec<_> = system.running(&Antigravity.watched());
        numbers.into_iter().map(|p| p.number).collect::<Vec<_>>()
    };
    let look = System::default();
    let before = mine(&look);
    let working = Working::on(&held, &world.home, "agy --continue");
    let _ = look.running(&Codex.watched());
    assert_eq!(mine(&look), before, "the first answer serves the look");
    assert!(mine(&System::default()).contains(&working.0.id()));
}
