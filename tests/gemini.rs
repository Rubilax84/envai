//! Gemini CLI beside Claude and Codex: where it keeps a profile, how its
//! login is seen without being read, and the built program with a shell
//! script in place of Gemini.
mod support;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use envai::core::agent::{Account, AgentKind, Home, Outside};
use envai::core::claude::Claude;
use envai::core::codex::Codex;
use envai::core::gemini::{Gemini, command, kept_in};
use envai::core::identity::{Login, Logins};
use envai::core::registry::{Registry, RegistryStore};
use envai::core::shell::Shell;
use support::*;

const GEMINI: AgentKind = AgentKind::Gemini;
const OUTER_LOGINS: [&str; 4] = [
    "GEMINI_API_KEY",
    "GOOGLE_API_KEY",
    "GOOGLE_APPLICATION_CREDENTIALS",
    "GOOGLE_CLOUD_ACCESS_TOKEN",
];

/// The Keychain is never asked about a Gemini login.
struct NoKeychain;

impl Logins for NoKeychain {
    fn find(&self, service: &str, _: Option<&str>) -> Login {
        panic!("the Keychain was asked for {service}")
    }
}

fn envs(command: &Command) -> Vec<(String, Option<String>)> {
    let text = |value: &std::ffi::OsStr| value.to_str().unwrap().to_owned();
    command
        .get_envs()
        .map(|(name, value)| (text(name), value.map(text)))
        .collect()
}

#[test]
fn gemini_starts_on_its_profile_with_its_secrets_kept_there() {
    let world = World::new();
    let profile = world.home.join(".gemini-work");
    let moved = command(Some(&profile), &world.root());
    let set = envs(&moved);
    let has = |name: &str, value: Option<&str>| {
        set.contains(&(name.to_owned(), value.map(str::to_owned)))
    };
    assert!(has("GEMINI_CLI_HOME", profile.to_str()));
    assert!(has("GEMINI_FORCE_FILE_STORAGE", Some("true")), "{set:?}");
    assert!(has("GEMINI_FORCE_ENCRYPTED_FILE_STORAGE", None), "{set:?}");
    for name in OUTER_LOGINS {
        assert!(has(name, None), "{name}");
    }
    assert_eq!(moved.get_current_dir(), Some(world.root().as_path()));
    assert_eq!(moved.get_program(), "gemini");
    let usual = command(None, &world.home);
    assert_eq!(
        envs(&usual),
        [("GEMINI_CLI_HOME".to_owned(), None)],
        "as it is without envai"
    );
}

#[test]
fn the_usual_profile_is_gemini_as_it_is_and_another_keeps_its_gemini_inside() {
    let world = World::new();
    let usual = world.home.join(".gemini");
    let work = world.home.join(".gemini-work");
    assert_eq!(kept_in(&usual, &world.home), usual);
    assert_eq!(kept_in(&work, &world.home), work.join(".gemini"));
    let started = Gemini.at_work(&usual, &world.home, &world.root());
    assert_eq!(envs(&started), [("GEMINI_CLI_HOME".to_owned(), None)]);
    let started = Gemini.at_work(&work, &world.home, &world.root());
    let home = (
        "GEMINI_CLI_HOME".to_owned(),
        work.to_str().map(str::to_owned),
    );
    assert!(envs(&started).contains(&home));
}

#[test]
fn a_gemini_profile_is_known_by_what_gemini_cli_leaves_not_by_its_folder() {
    let world = World::new();
    assert!(!Gemini.has_usual(&world.home), "never ran");
    world.write(".gemini/antigravity-cli/state.json", "{}");
    world.write(".gemini/GEMINI.md", "");
    assert!(!Gemini.has_usual(&world.home), "Antigravity alone");
    for mark in [
        "oauth_creds.json",
        "google_accounts.json",
        "settings.json",
        "installation_id",
        "projects.json",
    ] {
        let dir = world.home.join(format!(".gemini-{mark}"));
        assert!(!Gemini.is_profile(&dir), "{mark}: nothing yet");
        world.write(&format!(".gemini-{mark}/{mark}"), "{}");
        assert!(!Gemini.is_profile(&dir), "{mark}: Gemini writes inside");
        world.write(&format!(".gemini-{mark}/.gemini/{mark}"), "{}");
        assert!(Gemini.is_profile(&dir), "{mark}");
    }
    world.write(".gemini/settings.json", "{}");
    assert!(Gemini.has_usual(&world.home));
}

#[test]
fn a_gemini_login_is_seen_by_its_file_and_its_address_told_for_google_only() {
    let world = World::new();
    let profile = world.home.join(".gemini-work");
    let kept = profile.join(".gemini");
    fs::create_dir_all(&kept).unwrap();
    let who = || Gemini.identity(&profile, &world.home, &NoKeychain);
    let how = || Gemini.how_signed_in(&profile, &world.home).unwrap();
    assert_eq!(
        (who().login, who().email, how()),
        (Login::Absent, None, None)
    );
    world.write(
        ".gemini-work/.gemini/google_accounts.json",
        r#"{"active":"ann@example.com","old":[]}"#,
    );
    world.write(".gemini-work/.gemini/gemini-credentials.json", "sealed");
    assert_eq!(who().login, Login::Held);
    assert_eq!(who().email, None, "a key has no address");
    assert_eq!(how().as_deref(), Some("API key"));
    world.write(".gemini-work/.gemini/oauth_creds.json", "{}");
    assert_eq!(who().email.as_deref(), Some("ann@example.com"));
    assert_eq!(
        how().as_deref(),
        Some("Google account"),
        "Google comes first"
    );
    for (accounts, address) in [
        (r#"{"active":null,"old":["x@example.com"]}"#, None),
        (r#"{"active":""}"#, None),
        ("not json", None),
    ] {
        world.write(".gemini-work/.gemini/google_accounts.json", accounts);
        assert_eq!(who().email.as_deref(), address, "{accounts}");
        assert_eq!(who().login, Login::Held, "{accounts}");
    }
    let strange = r#"{"active":"a\u001b[31m@b\u202e.com"}"#;
    world.write(".gemini-work/.gemini/google_accounts.json", strange);
    let shown = who().email.unwrap();
    assert!(!shown.contains(['\u{1b}', '\u{202e}']), "{shown:?}");
    assert!(
        shown.starts_with('a') && shown.ends_with(".com"),
        "{shown:?}"
    );
    fs::remove_file(kept.join("google_accounts.json")).unwrap();
    assert_eq!(who().email, None, "no note of the account");
    fs::remove_file(kept.join("oauth_creds.json")).unwrap();
    fs::remove_file(kept.join("gemini-credentials.json")).unwrap();
    fs::create_dir(kept.join("oauth_creds.json")).unwrap();
    assert_eq!(who().login, Login::Absent, "a folder is no login");
}

#[test]
fn a_login_in_a_folder_that_may_not_be_looked_into_is_unseen() {
    let world = World::new();
    let profile = world.home.join(".gemini-work");
    let kept = profile.join(".gemini");
    fs::create_dir_all(&kept).unwrap();
    fs::set_permissions(&kept, fs::Permissions::from_mode(0o000)).unwrap();
    let looked = fs::metadata(kept.join("oauth_creds.json"));
    let who = Gemini.identity(&profile, &world.home, &NoKeychain);
    fs::set_permissions(&kept, fs::Permissions::from_mode(0o755)).unwrap();
    match looked {
        Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => {
            assert_eq!(who.login, Login::Unseen);
        }
        _ => eprintln!("this user may look into any folder"),
    }
}

#[test]
fn signing_out_takes_the_login_and_the_kept_secrets_and_nothing_else() {
    let world = World::new();
    let profile = world.home.join(".gemini-work");
    for file in [
        "oauth_creds.json",
        "gemini-credentials.json",
        "google_accounts.json",
        "settings.json",
    ] {
        world.write(&format!(".gemini-work/.gemini/{file}"), "{}");
    }
    Gemini.sign_out(&profile, &world.home).unwrap();
    let kept = profile.join(".gemini");
    assert!(!kept.join("oauth_creds.json").exists());
    assert!(!kept.join("gemini-credentials.json").exists());
    assert!(kept.join("google_accounts.json").exists() && kept.join("settings.json").exists());
    Gemini
        .sign_out(&profile, &world.home)
        .expect("nothing left to take");
    fs::create_dir(kept.join("oauth_creds.json")).unwrap();
    let error = Gemini.sign_out(&profile, &world.home).unwrap_err();
    assert!(error.to_string().contains("cannot remove"), "{error}");
    fs::remove_dir(kept.join("oauth_creds.json")).unwrap();
    fs::create_dir(kept.join("gemini-credentials.json")).unwrap();
    let error = Gemini.sign_out(&profile, &world.home).unwrap_err();
    assert!(
        error.to_string().contains("gemini-credentials.json"),
        "{error}"
    );
}

#[test]
fn gemini_is_an_agent_envai_only_starts() {
    assert_eq!("gemini".parse::<AgentKind>().unwrap(), GEMINI);
    assert!(!Gemini.is_managed());
    assert_eq!(Gemini.title(), "Gemini");
    assert_eq!(Gemini.home_var(), "GEMINI_CLI_HOME");
    assert_eq!(Gemini.usual_name(), "gemini");
    assert!(AgentKind::Claude.outside().is_none());
    assert_eq!(AgentKind::Codex.outside().unwrap().title(), Codex.title());
    assert_eq!(GEMINI.outside().unwrap().title(), "Gemini");
    assert!(Claude.is_managed());
    for kind in AgentKind::ALL {
        let managed = kind.agent().is_managed();
        assert_eq!(managed, kind.outside().is_none(), "{kind:?}");
    }
    let hook = Shell::Zsh.hook();
    assert!(
        hook.contains("unalias gemini") && hook.contains("envai run --agent gemini --"),
        "{hook}"
    );
}

/// A Gemini that writes down how it was started, and signs in when it
/// starts with nothing to do.
const FAKE_GEMINI: &str = r#"#!/bin/sh
echo "$PWD|${GEMINI_CLI_HOME-none}|${GEMINI_FORCE_FILE_STORAGE-none}|${GEMINI_FORCE_ENCRYPTED_FILE_STORAGE-none}|${GEMINI_API_KEY-none}|${GOOGLE_API_KEY-none}|${GOOGLE_APPLICATION_CREDENTIALS-none}|${GOOGLE_CLOUD_ACCESS_TOKEN-none}|$*" >> "$HOME/calls"
kept="${GEMINI_CLI_HOME:-$HOME}/.gemini"
if [ -z "$*" ] && [ ! -f "$HOME/refused" ]; then
  mkdir -p "$kept"
  echo '{}' > "$kept/oauth_creds.json"
  echo '{"active":"ann@example.com","old":[]}' > "$kept/google_accounts.json"
fi
"#;

struct Cli {
    world: World,
}

impl Cli {
    fn new() -> Self {
        let world = World::new();
        fs::create_dir_all(world.home.join(".Trash")).unwrap();
        let gemini = world.write("usual/gemini", FAKE_GEMINI);
        fs::set_permissions(gemini, fs::Permissions::from_mode(0o755)).unwrap();
        world.write(".gemini/settings.json", "{}");
        world.write(".gemini/antigravity-cli/state.json", "{}");
        world.write(".gemini-work/.gemini/settings.json", "{}");
        world.write(".gemini-stray/settings.json", "{}");
        world.write(".claude-work/.claude.json", "{}");
        fs::create_dir_all(world.home.join("other")).unwrap();
        Self { world }
    }

    fn command(&self, cwd: &Path, args: &[&str]) -> Command {
        let home = self.world.home.to_str().unwrap();
        let mut command = Command::new(env!("CARGO_BIN_EXE_envai"));
        command
            .args(args)
            .current_dir(cwd)
            .env_clear()
            .env("PATH", format!("{home}/usual:/usr/bin:/bin"))
            .envs([
                ("SHELL", "/bin/zsh"),
                ("HOME", home),
                ("ENVAI_KEEP_SHELL", "1"),
            ])
            .envs(OUTER_LOGINS.map(|name| (name, "outer")))
            .env("GEMINI_FORCE_ENCRYPTED_FILE_STORAGE", "true")
            .env("HTTPS_PROXY", "http://127.0.0.1:9")
            .stdin(Stdio::null());
        command
    }

    fn at(&self, cwd: &Path, args: &[&str]) -> Output {
        self.command(cwd, args).output().unwrap()
    }

    fn ok(&self, cwd: &Path, args: &[&str]) -> String {
        let (went, said) = said(&self.at(cwd, args));
        assert!(went, "{args:?}: {said}");
        said
    }

    fn fails(&self, cwd: &Path, args: &[&str]) -> String {
        let (went, said) = said(&self.at(cwd, args));
        assert!(!went, "{args:?}: {said}");
        said
    }

    fn calls(&self) -> Vec<String> {
        let calls = fs::read_to_string(self.world.home.join("calls")).unwrap_or_default();
        let calls = calls.lines().map(str::to_owned).collect();
        let _ = fs::remove_file(self.world.home.join("calls"));
        calls
    }

    fn work(&self) -> PathBuf {
        self.world.home.join(".gemini-work")
    }

    fn registry(&self) -> Registry {
        RegistryStore::new(self.world.paths.registry_file())
            .load()
            .unwrap()
    }
}

fn said(output: &Output) -> (bool, String) {
    let said = [&output.stdout[..], &output.stderr].concat();
    (output.status.success(), String::from_utf8(said).unwrap())
}

/// One call of the fake Gemini: where it ran, its profile, how it keeps
/// secrets, the logins from outside it saw, and what it was asked.
fn call(cwd: &Path, profile: Option<&Path>, kept: bool, outer: &str, args: &str) -> String {
    let profile = profile.map_or("none".to_owned(), |p| p.display().to_string());
    let (file, keychain) = match kept {
        true => ("true", "none"),
        false => ("none", "true"),
    };
    let outer = [outer; 4].join("|");
    format!(
        "{}|{profile}|{file}|{keychain}|{outer}|{args}",
        cwd.display()
    )
}

#[test]
fn a_folder_told_to_use_a_gemini_profile_starts_it_there_without_the_logins_outside() {
    let cli = Cli::new();
    let (app, work) = (cli.world.root(), cli.work());
    let said = cli.ok(&app, &["use", "gemini-work"]);
    assert!(
        said.contains("uses gemini-work") && said.contains("gemini in ~/work/app"),
        "{said}"
    );
    assert_eq!(cli.registry().folders_of(GEMINI)[&app], work);
    assert!(cli.registry().folders.is_empty(), "Claude is not moved");
    cli.ok(&app, &["run", "--agent", "gemini", "--", "-m", "flash"]);
    assert_eq!(
        cli.calls(),
        [call(&app, Some(&work), true, "none", "-m flash")]
    );
    let other = cli.world.home.join("other");
    let said = cli.fails(&other, &["run", "--agent", "gemini"]);
    assert!(said.contains("no profile is used in this folder"), "{said}");
    cli.ok(&other, &["run", "--agent", "gemini", "--profile", "gemini"]);
    assert_eq!(
        cli.calls(),
        [call(&other, None, false, "outer", "")],
        "the usual one as it is without envai"
    );
    for (named, profile) in [(&cli.world.home, None), (&work, Some(work.as_path()))] {
        let mut run = cli.command(&other, &["run", "--agent", "gemini"]);
        run.env("GEMINI_CLI_HOME", named);
        let (went, told) = crate::said(&run.output().unwrap());
        assert!(went, "{told}");
        let outer = profile.map_or("outer", |_| "none");
        let expected = call(&other, profile, profile.is_some(), outer, "");
        assert_eq!(cli.calls(), [expected], "the terminal names {named:?}");
    }
    let said = cli.fails(&other, &["run", "--agent", "gemini", "--profile", "work"]);
    assert!(
        said.contains("is a Claude profile, not a Gemini one"),
        "{said}"
    );
}

#[test]
fn gemini_profiles_are_listed_with_their_badge_and_a_stray_folder_is_not() {
    let cli = Cli::new();
    let other = cli.world.home.join("other");
    let list = cli.ok(&other, &["list"]);
    let line = |name: &str| {
        list.lines()
            .find(|line| line.contains(&format!(" {name} ")))
            .unwrap_or_else(|| panic!("{name}: {list}"))
            .to_owned()
    };
    assert!(line("gemini").contains("Gemini"), "{list}");
    assert!(line("gemini-work").contains("Gemini"), "{list}");
    assert!(!list.contains("gemini-stray"), "{list}");
    let json: serde_json::Value =
        serde_json::from_str(&cli.ok(&other, &["list", "--json"])).unwrap();
    let agents: Vec<_> = json
        .as_array()
        .unwrap()
        .iter()
        .filter(|profile| profile["agent"] == "gemini")
        .map(|profile| profile["name"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(agents, ["gemini", "gemini-work"], "{json}");
}

#[test]
fn a_gemini_profile_signs_in_in_its_own_folder_and_out_by_its_files() {
    let cli = Cli::new();
    let (app, work, home) = (cli.world.root(), cli.work(), cli.world.home.clone());
    let said = cli.ok(&app, &["status", "gemini-work"]);
    assert!(
        said.contains("not signed in") && said.contains("~/.gemini-work"),
        "{said}"
    );
    let said = cli.ok(&app, &["login", "gemini-work"]);
    assert!(
        said.contains("Signed in to gemini-work with Google account"),
        "{said}"
    );
    assert!(
        said.starts_with("Gemini opens: choose how to sign in, then leave it with /quit\n"),
        "{said}"
    );
    assert_eq!(cli.calls(), [call(&work, Some(&work), true, "none", "")]);
    let kept = work.join(".gemini");
    assert!(kept.join("oauth_creds.json").exists());
    let json: serde_json::Value =
        serde_json::from_str(&cli.ok(&app, &["status", "gemini-work", "--json"])).unwrap();
    assert_eq!(json["agent"], "gemini");
    assert_eq!(json["login"], "Google account");
    let list = cli.ok(&app, &["list"]);
    let line = list
        .lines()
        .find(|line| line.contains(" gemini-work "))
        .unwrap();
    assert!(line.contains("ann@example.com"), "{list}");
    cli.ok(&app, &["logout", "gemini-work"]);
    assert!(cli.calls().is_empty(), "Gemini is not asked");
    assert!(!kept.join("oauth_creds.json").exists());
    let said = cli.ok(&app, &["status", "gemini-work"]);
    assert!(said.contains("not signed in"), "{said}");
    fs::write(home.join("refused"), "").unwrap();
    let said = cli.fails(&app, &["login", "gemini-work"]);
    assert!(
        said.contains("Gemini did not sign in. Try again with envai login gemini-work"),
        "{said}"
    );
    for verb in ["login", "logout"] {
        let said = cli.fails(&app, &[verb, "gemini"]);
        assert!(said.contains("this is your usual Gemini"), "{verb}: {said}");
    }
    fs::remove_file(home.join("usual/gemini")).unwrap();
    let said = cli.fails(&app, &["login", "gemini-work"]);
    assert!(
        said.contains(
            "Gemini is not installed. Install it with: npm install -g @google/gemini-cli"
        ),
        "not installed: {said}"
    );
    cli.ok(&app, &["use", "gemini-work"]);
    let said = cli.fails(&app, &["run", "--agent", "gemini"]);
    assert!(
        said.contains(
            "Gemini is not installed. Install it with: npm install -g @google/gemini-cli"
        ),
        "not installed: {said}"
    );
}

#[test]
fn a_gemini_profile_envai_made_signs_in_inside_and_is_trashed() {
    let cli = Cli::new();
    let app = cli.world.root();
    let said = cli.ok(&app, &["add", "team", "--agent", "gemini", "--no-login"]);
    assert!(said.contains("envai use team"), "{said}");
    let home = cli.world.paths.profiles_dir().join("team/home");
    assert_eq!(cli.registry().profiles[&home].agent, GEMINI);
    cli.ok(&app, &["login", "team"]);
    assert!(home.join(".gemini/oauth_creds.json").exists());
    let said = cli.ok(&app, &["status", "team"]);
    assert!(said.contains("signed in with Google account"), "{said}");
    fs::remove_dir_all(&home).unwrap();
    let said = cli.ok(&app, &["login", "team"]);
    assert!(
        said.contains("Signed in to team"),
        "a folder gone is made again: {said}"
    );
    let said = cli.ok(&app, &["rm", "team", "--yes"]);
    assert!(said.contains("It is in the Trash"), "{said}");
    assert!(!said.contains("could not sign out"), "{said}");
    assert!(!home.exists() && cli.registry().profiles.is_empty());
    let said = cli.fails(&app, &["rm", "gemini-work", "--yes"]);
    assert!(said.contains("was not made by envai"), "{said}");
    let said = cli.fails(&app, &["add", "x", "--agent", "gemini", "--base", "/tmp"]);
    assert!(
        said.contains("a base is for Claude profiles for now"),
        "{said}"
    );
}

#[test]
fn what_envai_does_for_claude_alone_is_refused_for_gemini() {
    let cli = Cli::new();
    let app = cli.world.root();
    for args in [
        vec!["config", "--profile", "gemini-work"],
        vec!["update", "gemini-work"],
        vec!["doctor", "gemini-work"],
    ] {
        let said = cli.fails(&app, &args);
        assert!(
            said.contains("gemini-work is a Gemini profile. envai does this for Claude profiles"),
            "{args:?}: {said}"
        );
    }
}
