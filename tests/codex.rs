//! Codex beside Claude: its profiles, where each folder starts it, how its
//! login is seen without being read, and the built program with a shell
//! script in place of Codex.
mod support;

use std::ffi::OsStr;
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::Mutex;

use envai::core::account;
use envai::core::agent::{Account, AgentKind, Home};
use envai::core::codex::{Codex, command, keychain_account, said_login};
use envai::core::identity::{Identity, Login, Logins};
use envai::core::profile::{Kind, Profile, Profiles};
use envai::core::registry::{Record, Registry, RegistryStore, Why};
use envai::core::shell::Shell;
use sha2::{Digest, Sha256};
use support::*;

const CODEX: AgentKind = AgentKind::Codex;
const CLAUDE: AgentKind = AgentKind::Claude;

#[test]
fn how_codex_says_it_is_signed_in_is_told_and_a_key_never_is() {
    assert_eq!(
        said_login("Logged in using ChatGPT\n").as_deref(),
        Some("ChatGPT")
    );
    let key =
        "API key configured - sk-envai***l-key\nAuthentication is checked when you send a request.";
    assert_eq!(said_login(key).as_deref(), Some("API key"));
    assert_eq!(
        said_login("Reading...\n  Logged in using access token\n").as_deref(),
        Some("access token")
    );
    assert_eq!(said_login("Not logged in\n"), None);
    assert_eq!(said_login(""), None);
    let strange = said_login("Logged in using \u{1b}[31mred\u{202e}").unwrap();
    assert!(!strange.contains(['\u{1b}', '\u{202e}']), "{strange:?}");
    let long = said_login(&format!("Logged in using {}", "x".repeat(100))).unwrap();
    assert_eq!(long.chars().count(), 32);
}

#[derive(Default)]
struct FakeLogins {
    held: Vec<String>,
    asked: Mutex<Vec<String>>,
}

impl Logins for FakeLogins {
    fn find(&self, service: &str, account: Option<&str>) -> Login {
        let name = format!("{service}/{}", account.unwrap_or("-"));
        let found = self.held.contains(&name);
        self.asked.lock().unwrap().push(name);
        match found {
            true => Login::Held,
            false => Login::Absent,
        }
    }
}

fn digest16(path: &Path) -> String {
    let digest = hex::encode(Sha256::digest(path.as_os_str().as_encoded_bytes()));
    format!("cli|{}", &digest[..16])
}

#[test]
fn the_keychain_entry_is_named_by_the_real_path_of_the_profile() {
    let world = World::new();
    let real = world.home.join(".codex-work");
    fs::create_dir_all(&real).unwrap();
    symlink(&real, world.home.join("link")).unwrap();
    assert_eq!(keychain_account(&real), digest16(&real));
    assert_eq!(keychain_account(&world.home.join("link")), digest16(&real));
    let gone = world.home.join("gone");
    assert_eq!(keychain_account(&gone), digest16(&gone), "as it is written");
}

#[test]
fn a_login_is_seen_in_its_file_or_in_the_keychain_and_never_read() {
    let world = World::new();
    let profile = world.home.join(".codex-work");
    fs::create_dir_all(&profile).unwrap();
    let account = format!("Codex Auth/{}", digest16(&profile));
    let who = |held: &[&str]| {
        let logins = FakeLogins {
            held: held.iter().map(|name| name.to_string()).collect(),
            ..Default::default()
        };
        let identity = Codex.identity(&profile, &world.home, &logins);
        (identity, logins.asked.into_inner().unwrap())
    };
    let (nobody, asked) = who(&[]);
    assert_eq!(nobody.login, Login::Absent);
    assert_eq!(asked, std::slice::from_ref(&account));
    let (kept, _) = who(&[&account]);
    assert_eq!(kept.login, Login::Held);
    assert_eq!(kept.email, None, "who it is lies inside the secret");
    let (elsewhere, _) = who(&["Codex Auth/cli|0000000000000000"]);
    assert_eq!(elsewhere.login, Login::Absent, "another profile's entry");
    fs::create_dir_all(profile.join("auth.json")).unwrap();
    let (not_a_file, asked) = who(&[]);
    assert_eq!(not_a_file.login, Login::Absent);
    assert_eq!(
        asked.len(),
        1,
        "a folder is not a login: the Keychain is asked"
    );
    fs::remove_dir(profile.join("auth.json")).unwrap();
    fs::write(profile.join("auth.json"), "{\"secret\":1}").unwrap();
    fs::set_permissions(profile.join("auth.json"), fs::Permissions::from_mode(0o000)).unwrap();
    let (filed, asked) = who(&[]);
    assert_eq!(filed.login, Login::Held, "seen without being opened");
    assert!(asked.is_empty());
}

fn named<'a>(profiles: &'a Profiles, name: &str) -> &'a Profile {
    profiles.named(name).unwrap()
}

#[test]
fn codex_profiles_are_found_beside_claude_s_and_named_apart() {
    let world = World::new();
    world.write(".claude-work/.claude.json", "{}");
    world.write(".codex-work/config.toml", "");
    world.write(".codex-tmp/tmp/x", "");
    let registry = Registry::default();
    let profiles = Profiles::names(&registry, &world.paths);
    let names: Vec<_> = profiles
        .list
        .iter()
        .map(|p| (p.agent, p.name.as_str()))
        .collect();
    assert_eq!(
        names,
        [(CLAUDE, "main"), (CLAUDE, "work"), (CODEX, "codex-work")],
        "nobody ran Codex here, and a folder of its scraps is no profile"
    );
    world.write(".codex/tmp/x", "");
    let profiles = Profiles::names(&registry, &world.paths);
    assert!(profiles.named("codex").is_err(), "scraps alone");
    world.write(".codex/history.jsonl", "");
    let profiles = Profiles::names(&registry, &world.paths);
    let usual = named(&profiles, "codex");
    assert_eq!((usual.agent, usual.kind), (CODEX, Kind::Usual));
    assert!(
        usual.is_default && named(&profiles, "main").is_default,
        "one each"
    );
    assert!(!named(&profiles, "codex-work").is_default);
    for mark in ["auth.json", "log", "sessions"] {
        let other = World::new();
        other.write(&format!(".codex-x/{mark}"), "");
        let found = Profiles::names(&Registry::default(), &other.paths);
        assert!(found.named("codex-x").is_ok(), "{mark}");
    }
}

#[test]
fn each_agent_has_its_own_default() {
    let world = World::new();
    world.write(".claude-work/.claude.json", "{}");
    world.write(".codex/config.toml", "");
    world.write(".codex-work/config.toml", "");
    let mut registry = Registry::default();
    *registry.default_of_mut(CODEX) = Some(world.home.join(".codex-work"));
    let profiles = Profiles::names(&registry, &world.paths);
    assert!(named(&profiles, "codex-work").is_default);
    assert!(!named(&profiles, "codex").is_default);
    assert!(
        named(&profiles, "main").is_default,
        "Claude's is not touched"
    );
    assert!(!named(&profiles, "work").is_default);
}

#[test]
fn a_folder_starts_each_agent_on_what_it_was_told_for_that_agent() {
    let world = World::new();
    let dir = |name: &str| world.home.join(name);
    let mut registry = Registry::default();
    registry
        .folders_of_mut(CODEX)
        .insert(dir("w"), dir(".codex-work"));
    registry.folders.insert(dir("c"), dir(".claude-work"));
    registry.nests.insert(dir("own"), Record::default());
    let place = |agent, folder: &str| registry.place(agent, &dir(folder), &world.paths);
    let codex = place(CODEX, "w/x").unwrap();
    assert_eq!(
        (codex.agent, codex.root, codex.why),
        (CODEX, dir("w"), Why::Told)
    );
    assert_eq!(codex.profile, dir(".codex-work"));
    assert_eq!(place(CLAUDE, "w/x"), None, "Claude was told nothing there");
    assert_eq!(place(CODEX, "c"), None);
    assert_eq!(place(CODEX, "own"), None, "a login of its own is Claude's");
    assert_eq!(place(CLAUDE, "own").unwrap().why, Why::Own);
    *registry.default_of_mut(CODEX) = Some(dir(".codex-work"));
    let default = registry.place(CODEX, &dir("z"), &world.paths).unwrap();
    assert_eq!(default.why, Why::Default);
    assert_eq!(registry.place(CLAUDE, &dir("z"), &world.paths), None);
    *registry.default_of_mut(CODEX) = Some(dir(".codex"));
    assert_eq!(
        registry.place(CODEX, &dir("z"), &world.paths),
        None,
        "the usual one"
    );
    registry
        .folders_of_mut(CODEX)
        .insert(dir("u"), dir(".codex"));
    let usual = registry.place(CODEX, &dir("u"), &world.paths).unwrap();
    assert!(usual.is_usual(&world.paths) && usual.is_said());
    let below = registry.below(CODEX, &world.home);
    assert!(below.is_empty(), "none of them is there");
    fs::create_dir_all(dir("w")).unwrap();
    assert_eq!(registry.below(CODEX, &world.home), [dir("w").as_path()]);
    assert!(
        registry.below(CLAUDE, &world.home).is_empty(),
        "Claude has no profile in Codex's folder"
    );
    fs::create_dir_all(dir("own")).unwrap();
    assert_eq!(registry.below(CLAUDE, &world.home), [dir("own").as_path()]);
    assert_eq!(
        registry.below(CODEX, &world.home),
        [dir("w").as_path()],
        "nor Codex in a folder with a Claude of its own"
    );
}

#[test]
fn a_list_of_claude_s_alone_is_written_and_read_as_before() {
    let world = World::new();
    let store = RegistryStore::new(world.paths.registry_file());
    let old =
        r#"{"nests":{},"profiles":{},"folders":{"/w":"/h/.claude-a"},"names":{},"default":null}"#;
    world.write(".config/envai/nests.json", old);
    let read = store.load().unwrap();
    assert_eq!(read.folders_of(CLAUDE).len(), 1);
    assert!(read.folders_of(CODEX).is_empty() && read.default_of(CODEX).is_none());
    store
        .update(|registry| {
            registry
                .folders_of_mut(CODEX)
                .insert("/x".into(), "/h/.codex-a".into());
            Ok(())
        })
        .unwrap();
    let written: serde_json::Value =
        serde_json::from_slice(&fs::read(world.paths.registry_file()).unwrap()).unwrap();
    let codex = &written["agents"]["codex"];
    assert_eq!(codex["folders"]["/x"], "/h/.codex-a");
    assert!(
        codex.get("default").is_none(),
        "what is not said is not written"
    );
    store
        .update(|registry| {
            registry.folders_of_mut(CODEX).clear();
            Ok(())
        })
        .unwrap();
    let written = fs::read_to_string(world.paths.registry_file()).unwrap();
    assert!(!written.contains("agents"), "{written}");
    let strange = r#"{"agents":{"codex":{"folders":{},"secret":1}}}"#;
    world.write(".config/envai/nests.json", strange);
    assert!(
        store.load().is_err(),
        "what this envai does not know is not passed over"
    );
}

#[test]
fn a_profile_that_is_forgotten_is_forgotten_by_every_agent() {
    let home = PathBuf::from("/h/.codex-a");
    let mut registry = Registry::default();
    registry
        .folders_of_mut(CODEX)
        .insert("/x".into(), home.clone());
    registry
        .folders_of_mut(CODEX)
        .insert("/y".into(), "/h/.codex-b".into());
    *registry.default_of_mut(CODEX) = Some(home.clone());
    registry.forget(&home);
    let left = &registry.agents[&CODEX];
    assert_eq!(left.folders.len(), 1);
    assert_eq!(left.default, None);
    registry.forget(Path::new("/h/.codex-b"));
    assert!(registry.agents.is_empty(), "nothing said of Codex any more");
}

#[test]
fn only_claude_is_asked_when_its_login_ends() {
    let profile = |agent, login| Profile {
        agent,
        name: String::new(),
        kind: Kind::Found,
        home: PathBuf::new(),
        identity: Identity {
            login,
            ..Default::default()
        },
        record: None,
        folders: Default::default(),
        is_default: false,
    };
    let list = [
        profile(CLAUDE, Login::Held),
        profile(CODEX, Login::Held),
        profile(CLAUDE, Login::Absent),
    ];
    let asked: Vec<_> = account::ending(&list)
        .map(|p| (p.agent, p.identity.login))
        .collect();
    assert_eq!(asked, [(CLAUDE, Login::Held)]);
}

#[test]
fn codex_starts_on_its_profile_and_without_the_logins_outside() {
    let world = World::new();
    let profile = world.home.join(".codex-work");
    let moved = command(OsStr::new("codex"), Some(&profile), &world.root());
    let envs: Vec<_> = moved.get_envs().collect();
    assert!(envs.contains(&("CODEX_HOME".as_ref(), Some(profile.as_os_str()))));
    for name in ["CODEX_API_KEY", "OPENAI_API_KEY"] {
        assert!(envs.contains(&(name.as_ref(), None)), "{name}");
    }
    assert_eq!(moved.get_current_dir(), Some(world.root().as_path()));
    let usual = command(OsStr::new("codex"), None, &world.home);
    let envs: Vec<_> = usual.get_envs().collect();
    assert_eq!(
        envs,
        [("CODEX_HOME".as_ref(), None)],
        "as it is without envai"
    );
}

#[test]
fn agents_are_named_as_they_are_typed() {
    assert_eq!("codex".parse::<AgentKind>().unwrap(), CODEX);
    assert_eq!("claude".parse::<AgentKind>().unwrap(), CLAUDE);
    let error = "Codex".parse::<AgentKind>().unwrap_err().to_string();
    assert!(error.contains("claude, codex"), "{error}");
    assert!(!Codex.is_managed() && envai::core::claude::Claude.is_managed());
    assert_eq!(Codex.title(), "Codex");
}

/// `codex` in a terminal where `envai which --agent codex` ends with `status`.
fn typed_codex(shell: Shell, program: &str, status: &str) -> String {
    let world = World::new();
    for (name, text) in [
        ("codex", "echo usual codex".to_owned()),
        ("claude", "echo usual claude".to_owned()),
        (
            "envai",
            format!("[ \"$1 $2 $3\" = 'which --agent codex' ] && {{ {status}; }}\necho \"own $*\""),
        ),
    ] {
        let file = world.write(&format!("bin/{name}"), &format!("#!/bin/sh\n{text}\n"));
        fs::set_permissions(file, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let script = world.write("script", &format!("{}\ncodex a b", shell.hook()));
    let output = Command::new(program)
        .arg(script)
        .env_clear()
        .env("HOME", &world.home)
        .env(
            "PATH",
            format!("{}:/usr/bin:/bin", world.home.join("bin").display()),
        )
        .output()
        .unwrap();
    String::from_utf8([output.stdout, output.stderr].concat()).unwrap()
}

#[test]
fn typing_codex_asks_envai_about_codex() {
    let shells = [
        (Shell::Bash, "/bin/bash"),
        (Shell::Zsh, "/bin/zsh"),
        (Shell::Fish, "/usr/bin/fish"),
    ];
    for (shell, program) in shells {
        if shell != Shell::Bash && !Path::new(program).exists() {
            continue;
        }
        assert_eq!(
            typed_codex(shell, program, "exit 0"),
            "own run --agent codex -- a b\n"
        );
        assert_eq!(
            typed_codex(shell, program, "exit 1"),
            "own scan codex --guard -- a b\nusual codex\n",
            "where no profile is used, envai scans first"
        );
        let crash = typed_codex(shell, program, "exit 101");
        assert!(crash.contains("no Codex was started"), "{crash}");
    }
    let hook = Shell::Zsh.hook();
    assert!(hook.contains("command envai which --quiet") && hook.contains("unalias codex"));
}

/// A Codex that writes down how it was started.
const FAKE_CODEX: &str = r#"#!/bin/sh
echo "$PWD|${CODEX_HOME-none}|${OPENAI_API_KEY-none}|${CODEX_API_KEY-none}|$*" >> "$HOME/calls"
auth="${CODEX_HOME:-$HOME/.codex}/auth.json"
case "$*" in
  "login status") if [ -f "$HOME/mute" ]; then echo "Something new"; elif [ -f "$auth" ]; then echo "Logged in using ChatGPT" >&2; else echo "Not logged in" >&2; exit 1; fi ;;
  login) [ ! -f "$HOME/refused" ] && echo '{}' > "$auth" ;;
  logout) rm -f "$auth"; [ ! -f "$HOME/stuck" ] ;;
esac
"#;

struct Cli {
    world: World,
}

impl Cli {
    fn new() -> Self {
        let world = World::new();
        let codex = world.write("usual/codex", FAKE_CODEX);
        fs::set_permissions(codex, fs::Permissions::from_mode(0o755)).unwrap();
        world.write(".codex-work/config.toml", "");
        world.write(".codex/config.toml", "");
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
            .env("TMPDIR", self.world.temp())
            .envs([
                ("SHELL", "/bin/zsh"),
                ("HOME", home),
                ("ENVAI_KEEP_SHELL", "1"),
            ])
            .envs([
                ("OPENAI_API_KEY", "sk-outer"),
                ("CODEX_API_KEY", "sk-outer"),
            ])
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

    fn app(&self) -> PathBuf {
        self.world.root()
    }

    fn other(&self) -> PathBuf {
        self.world.home.join("other")
    }

    fn work(&self) -> PathBuf {
        self.world.home.join(".codex-work")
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

#[test]
fn a_folder_told_to_use_a_codex_profile_starts_codex_there() {
    let cli = Cli::new();
    let (app, work) = (cli.app(), cli.work());
    let said = cli.ok(&app, &["use", "codex-work"]);
    assert!(
        said.contains("uses codex-work") && said.contains("codex in ~/work/app"),
        "{said}"
    );
    assert!(!said.contains("claude"), "{said}");
    assert_eq!(cli.registry().folders_of(CODEX)[&app], work);
    assert!(cli.registry().folders.is_empty(), "Claude is not moved");
    assert_eq!(
        cli.ok(&app, &["which", "--agent", "codex"]),
        format!("{}\n", app.display())
    );
    assert_eq!(cli.at(&app, &["which", "--quiet"]).status.code(), Some(1));
    assert_eq!(
        cli.at(&cli.other(), &["which", "--agent", "codex", "--quiet"])
            .status
            .code(),
        Some(1)
    );
    let elsewhere = cli.fails(&cli.other(), &["which", "--agent", "codex"]);
    assert!(
        elsewhere.contains("no envai override for Codex here: codex starts directly")
            && !elsewhere.contains("cd ")
            && !elsewhere.contains("no profile is set"),
        "no folder of another agent is suggested: {elsewhere}"
    );
    cli.ok(&app, &["run", "--agent", "codex", "--", "a", "--b"]);
    let expected = format!("{}|{}|none|none|a --b", app.display(), work.display());
    assert_eq!(cli.calls(), [expected], "no key from outside");
    let said = cli.fails(&cli.other(), &["run", "--agent", "codex"]);
    assert!(
        said.contains("no profile is set for this folder: codex starts codex here"),
        "{said}"
    );
    let above = cli.fails(&cli.world.home, &["run", "--agent", "codex"]);
    assert!(above.contains("    cd ~/work/app\n"), "{above}");
    let above = cli.fails(&cli.world.home, &["run"]);
    assert!(
        above.contains("claude starts main here") && !above.contains("cd "),
        "Claude is not sent to a folder of Codex: {above}"
    );
    assert!(cli.calls().is_empty());
}

#[test]
fn a_profile_named_to_run_is_codex_s_and_the_usual_one_is_left_as_it_is() {
    let cli = Cli::new();
    let other = cli.other();
    cli.ok(
        &other,
        &[
            "run",
            "--agent",
            "codex",
            "--profile",
            "codex-work",
            "--",
            "x",
        ],
    );
    let work = cli.work();
    assert_eq!(
        cli.calls(),
        [format!(
            "{}|{}|none|none|x",
            other.display(),
            work.display()
        )]
    );
    let mut usual = cli.command(&other, &["run", "--agent", "codex", "--profile", "codex"]);
    usual.env("CODEX_HOME", &work);
    assert!(usual.output().unwrap().status.success());
    assert_eq!(
        cli.calls(),
        [format!("{}|none|sk-outer|sk-outer|", other.display())]
    );
    let said = cli.fails(&other, &["run", "--agent", "codex", "--profile", "main"]);
    assert!(said.contains("main is a profile of Claude"), "{said}");
    let said = cli.fails(&other, &["run", "--profile", "codex"]);
    assert!(
        said.contains("codex is a profile of Codex"),
        "not the usual Claude: {said}"
    );
    let said = cli.fails(&other, &["run", "--profile", "codex-work"]);
    assert!(said.contains("codex-work is a profile of Codex"), "{said}");
    let mut named = cli.command(&other, &["run", "--agent", "codex"]);
    named.env("CODEX_HOME", &work);
    assert!(
        named.output().unwrap().status.success(),
        "the terminal names it"
    );
    assert_eq!(
        cli.calls(),
        [format!("{}|{}|none|none|", other.display(), work.display())]
    );
    cli.ok(&other, &["use", "codex"]);
    cli.ok(&other, &["run", "--agent", "codex"]);
    assert_eq!(
        cli.calls(),
        [format!("{}|none|sk-outer|sk-outer|", other.display())]
    );
}

#[test]
fn a_codex_profile_signs_in_and_out_from_the_home_folder() {
    let cli = Cli::new();
    let (app, work, home) = (cli.app(), cli.work(), cli.world.home.clone());
    let said = cli.ok(&app, &["status", "codex-work"]);
    assert!(
        said.contains("not signed in") && said.contains("~/.codex-work"),
        "{said}"
    );
    cli.calls();
    let said = cli.ok(&app, &["login", "codex-work"]);
    assert!(
        said.contains("Signed in to codex-work with ChatGPT"),
        "{said}"
    );
    assert!(!said.contains("/quit"), "Codex signs in and ends: {said}");
    let calls = cli.calls();
    assert_eq!(
        calls[0],
        format!("{}|{}|none|none|login", home.display(), work.display())
    );
    assert!(work.join("auth.json").exists());
    cli.ok(&app, &["use", "codex-work"]);
    let said = cli.ok(&app, &["status", "codex-work"]);
    assert!(
        said.contains("signed in with ChatGPT") && said.contains("~/work/app"),
        "{said}"
    );
    let json: serde_json::Value =
        serde_json::from_str(&cli.ok(&app, &["status", "codex-work", "--json"])).unwrap();
    assert_eq!(json["agent"], "codex");
    assert_eq!(json["login"], "ChatGPT");
    assert_eq!(json["folders"][0], app.to_str().unwrap());
    let list = cli.ok(&app, &["list"]);
    let line = list
        .lines()
        .find(|line| line.contains("codex-work"))
        .unwrap();
    assert!(
        line.contains("signed in") && line.contains("Codex"),
        "{line}"
    );
    let here = list
        .lines()
        .skip_while(|line| !line.contains("codex-work"))
        .nth(1);
    assert!(
        here.unwrap().contains("~/work/app  ◀ you are here"),
        "{list}"
    );
    let main = list
        .lines()
        .skip_while(|line| !line.contains("main"))
        .nth(1);
    assert!(
        main.unwrap().contains("everywhere else  ◀ you are here"),
        "{list}"
    );
    cli.calls();
    cli.ok(&app, &["logout", "codex-work"]);
    assert_eq!(
        cli.calls(),
        [format!(
            "{}|{}|none|none|logout",
            home.display(),
            work.display()
        )]
    );
    assert!(!work.join("auth.json").exists());
    fs::write(home.join("stuck"), "").unwrap();
    let said = cli.fails(&app, &["logout", "codex-work"]);
    assert!(said.contains("Codex did not sign out"), "{said}");
    fs::write(home.join("mute"), "").unwrap();
    let said = cli.ok(&app, &["login", "codex-work"]);
    assert!(
        said.trim_end().ends_with("Signed in to codex-work"),
        "{said}"
    );
    fs::remove_file(home.join("mute")).unwrap();
    fs::write(home.join("refused"), "").unwrap();
    let said = cli.fails(&app, &["login", "codex-work"]);
    assert!(
        said.contains("Codex did not sign in. Try again with envai login codex-work"),
        "{said}"
    );
    for verb in ["login", "logout"] {
        let said = cli.fails(&app, &[verb, "codex"]);
        assert!(said.contains("this is your usual Codex"), "{verb}: {said}");
    }
    let said = cli.ok(&app, &["status", "codex"]);
    assert!(
        said.contains("~/.codex") && said.contains("not signed in"),
        "{said}"
    );
    let said = cli.fails(&app, &["status", "codex-gone"]);
    assert!(said.contains("there is no profile 'codex-gone'"), "{said}");
}

#[test]
fn what_envai_does_for_claude_alone_is_refused_for_codex() {
    let cli = Cli::new();
    let app = cli.app();
    for args in [
        vec!["config", "--profile", "codex-work"],
        vec!["update", "codex-work"],
        vec!["doctor", "codex-work"],
        vec!["why", "x", "--profile", "codex-work"],
        vec!["github", "--profile", "codex-work"],
        vec!["group", "--profile", "codex-work"],
    ] {
        let said = cli.fails(&app, &args);
        assert!(
            said.contains(
                "codex-work is a profile of Codex. envai does this for Claude profiles for now"
            ),
            "{args:?}: {said}"
        );
    }
    let said = cli.fails(&app, &["add", "x", "--agent", "codex", "--base", "/tmp"]);
    assert!(
        said.contains("a base is for Claude profiles for now"),
        "{said}"
    );
    assert!(cli.registry().profiles.is_empty());
    let said = cli.fails(&app, &["add", "x", "--agent", "aider"]);
    assert!(
        said.contains("there is no agent 'aider'. Agents: claude, codex, agy"),
        "{said}"
    );
}

#[test]
fn a_codex_profile_envai_made_is_signed_out_and_trashed() {
    let cli = Cli::new();
    let app = cli.app();
    let said = cli.ok(&app, &["add", "team", "--agent", "codex", "--no-login"]);
    assert!(said.contains("envai use team"), "{said}");
    let home = cli.world.paths.profiles_dir().join("team/home");
    assert!(home.is_dir());
    assert_eq!(cli.registry().profiles[&home].agent, CODEX);
    let said = cli.fails(&app, &["add", "team", "--agent", "codex"]);
    assert!(said.contains("there is already a profile 'team'"), "{said}");
    cli.ok(&app, &["use", "team"]);
    cli.ok(&app, &["login", "team"]);
    let said = cli.ok(&app, &["status", "team"]);
    assert!(said.contains("signed in with ChatGPT"), "{said}");
    cli.calls();
    let said = cli.ok(&app, &["rm", "team", "--yes"]);
    assert!(said.contains("It is in the Trash"), "{said}");
    let logout = format!(
        "{}|{}|none|none|logout",
        cli.world.home.display(),
        home.display()
    );
    assert_eq!(cli.calls(), [logout], "signed out before the move");
    assert!(!home.exists() && cli.registry().profiles.is_empty());
    assert!(
        cli.registry().agents.is_empty(),
        "no folder uses it any more"
    );
    let said = cli.fails(&app, &["rm", "codex-work"]);
    assert!(said.contains("--yes"), "{said}");
    assert!(cli.work().exists());
    let said = cli.ok(&app, &["rm", "codex-work", "--yes"]);
    assert!(said.contains("It is in the Trash"), "{said}");
    assert!(!cli.work().exists());
    assert!(
        cli.world
            .trashed("envai .codex-work")
            .join("config.toml")
            .exists()
    );
    let said = cli.fails(&app, &["rm", "codex", "--yes"]);
    assert!(
        said.contains("usual Codex") && said.contains("envai leaves it as it is"),
        "{said}"
    );
    assert!(cli.world.home.join(".codex").exists());
    cli.ok(&app, &["add", "late", "--agent", "codex", "--no-login"]);
    fs::write(cli.world.home.join("stuck"), "").unwrap();
    let said = cli.ok(&app, &["rm", "late", "--yes"]);
    assert!(said.contains("under Codex Auth"), "{said}");
}

#[test]
fn unuse_sets_every_agent_of_the_folder_free_and_defaults_are_each_agent_s() {
    let cli = Cli::new();
    let app = cli.app();
    cli.ok(&app, &["use", "codex-work"]);
    cli.ok(&app, &["use", "main"]);
    assert_eq!(cli.registry().folders.len(), 1);
    let said = cli.ok(&app, &["unuse"]);
    assert!(
        said.contains("~/work/app is back on main and codex"),
        "{said}"
    );
    assert!(cli.registry().folders.is_empty() && cli.registry().agents.is_empty());
    let said = cli.fails(&app, &["unuse"]);
    assert!(said.contains("was not told to use a profile"), "{said}");
    assert_eq!(cli.ok(&app, &["default", "--agent", "codex"]), "codex\n");
    let said = cli.fails(&app, &["default", "codex-work", "--agent", "claude"]);
    assert!(
        said.contains("codex-work is a Codex profile, not Claude: nothing was changed"),
        "{said}"
    );
    assert_eq!(
        cli.ok(&app, &["default", "--agent", "codex"]),
        "codex\n",
        "refused before any change"
    );
    assert_eq!(cli.ok(&app, &["default"]), "main\n", "nor Claude's");
    cli.ok(&app, &["default", "codex-work", "--agent", "codex"]);
    assert_eq!(
        cli.registry().default_of(CODEX),
        Some(&cli.work()),
        "its own agent"
    );
    cli.ok(&app, &["default", "codex"]);
    cli.ok(&app, &["default", "codex-work"]);
    assert_eq!(
        cli.ok(&app, &["default", "--agent", "codex"]),
        "codex-work\n"
    );
    assert_eq!(cli.ok(&app, &["default"]), "main\n", "Claude's stays");
    assert_eq!(cli.registry().default_of(CODEX), Some(&cli.work()));
    assert_eq!(
        cli.ok(&app, &["which", "--agent", "codex"]),
        format!("{}\n", app.display())
    );
    cli.ok(&app, &["default", "codex"]);
    assert!(cli.registry().agents.is_empty());
}

#[test]
fn a_codex_profile_has_no_claude_sessions_and_no_claude_version() {
    let cli = Cli::new();
    let app = cli.app();
    let pid = std::process::id();
    let session = format!(r#"{{"pid":{pid},"sessionId":"s","cwd":"/w","startedAt":1}}"#);
    cli.world
        .write(&format!(".codex-work/sessions/{pid}.json"), &session);
    let list = cli.ok(&app, &["list"]);
    assert!(!list.contains('▶'), "{list}");
    let version = cli.world.write(".local/share/claude/versions/2.1.330", "");
    fs::create_dir_all(cli.world.home.join(".local/bin")).unwrap();
    symlink(version, cli.world.home.join(".local/bin/claude")).unwrap();
    let versions = cli.ok(&app, &["versions"]);
    assert!(
        versions.contains("main") && !versions.contains("codex"),
        "{versions}"
    );
}

#[cfg(target_os = "macos")]
#[test]
fn a_running_codex_is_told_in_its_profile_with_its_folder() {
    let cli = Cli::new();
    let held = cli.world.write(".codex-work/state_5.sqlite", "");
    let folder = &cli.world.root();
    let _daemon = Working::on(&held, folder, "codex app-server --listen unix:///s");
    let _working = Working::on(&held, folder, "codex resume --last");
    let said = cli.ok(&cli.other(), &["list", "--json"]);
    let list: serde_json::Value = serde_json::from_str(&said).unwrap();
    let running = |name: &str| {
        let profiles = list.as_array().unwrap();
        let profile = profiles.iter().find(|p| p["name"] == name).unwrap();
        profile["running"].as_array().unwrap().clone()
    };
    let told = running("codex-work");
    assert_eq!(told.len(), 1, "the daemon is nobody at work: {list}");
    assert_eq!(told[0]["folder"], folder.to_str().unwrap());
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    let now = u64::try_from(now.unwrap().as_millis()).unwrap();
    let since = told[0]["since"].as_u64().unwrap();
    assert!(now - since < 60_000, "it began a moment ago: {list}");
    assert!(told[0].get("id").is_none(), "{list}");
    assert!(running("codex").is_empty(), "{list}");
}

#[test]
fn the_list_marks_what_each_agent_starts_where_the_person_is() {
    let cli = Cli::new();
    let other = cli.other();
    let list = cli.ok(&other, &["list"]);
    let usual = list
        .lines()
        .skip_while(|line| !line.starts_with("● codex ") && !line.starts_with("○ codex "));
    let usual: Vec<_> = usual.take(2).collect();
    assert!(
        usual[1].contains("everywhere else  ◀ you are here"),
        "{list}"
    );
    let mut named = cli.command(&other, &["list"]);
    named.env("CODEX_HOME", cli.work());
    let (_, list) = said(&named.output().unwrap());
    let usual = list
        .lines()
        .skip_while(|line| !line.starts_with("● codex ") && !line.starts_with("○ codex "));
    let usual: Vec<_> = usual.take(2).collect();
    assert!(
        !usual[1].contains('◀'),
        "the terminal names another: {list}"
    );
    let work: Vec<_> = list
        .lines()
        .skip_while(|line| !line.contains(" codex-work "))
        .take_while(|line| !line.is_empty())
        .collect();
    assert!(
        work.iter()
            .any(|line| line.contains("this terminal (CODEX_HOME)  ◀ you are here")),
        "the one it names gains the marker: {list}"
    );
    let mut claude = cli.command(&other, &["list"]);
    claude.env("CLAUDE_CONFIG_DIR", cli.world.home.join(".claude-work"));
    let (_, by_claude) = said(&claude.output().unwrap());
    let work: Vec<_> = by_claude
        .lines()
        .skip_while(|line| !line.contains(" work  "))
        .take_while(|line| !line.is_empty())
        .collect();
    assert!(
        work.iter()
            .any(|line| line.contains("this terminal (CLAUDE_CONFIG_DIR)  ◀ you are here")),
        "Claude's too: {by_claude}"
    );
    let main = list
        .lines()
        .skip_while(|line| !line.contains("main"))
        .nth(1);
    assert!(
        main.unwrap().contains("everywhere else  ◀ you are here"),
        "{list}"
    );
}

#[test]
fn a_profile_the_terminal_names_goes_before_the_default() {
    let cli = Cli::new();
    let app = cli.app();
    cli.ok(&app, &["default", "codex-work"]);
    let mut named = cli.command(&app, &["which", "--agent", "codex", "--quiet"]);
    named.env("CODEX_HOME", cli.world.home.join(".codex"));
    assert_eq!(
        named.output().unwrap().status.code(),
        Some(1),
        "plain codex keeps it"
    );
    cli.ok(&app, &["use", "codex-work"]);
    let mut told = cli.command(&app, &["which", "--agent", "codex", "--quiet"]);
    told.env("CODEX_HOME", cli.world.home.join(".codex"));
    assert_eq!(
        told.output().unwrap().status.code(),
        Some(0),
        "the folder was told"
    );
}

#[test]
fn a_login_without_an_address_is_still_a_login() {
    let profile = Profile {
        agent: CLAUDE,
        name: "x".into(),
        kind: Kind::Found,
        home: PathBuf::new(),
        identity: Identity {
            login: Login::Held,
            ..Default::default()
        },
        record: None,
        folders: Default::default(),
        is_default: false,
    };
    assert_eq!(envai::ui::listing::account(&profile), "signed in");
    assert_eq!(
        envai::ui::listing::tag(&profile),
        "Claude",
        "Claude without a plan still says it is Claude"
    );
    let claude_max = Profile {
        identity: Identity {
            plan: Some("Max 5x".into()),
            ..profile.identity.clone()
        },
        ..profile.clone()
    };
    assert_eq!(
        envai::ui::listing::tag(&claude_max),
        "Claude Max 5x",
        "the agent, then the plan"
    );
    let signed_out = Profile {
        identity: Identity {
            login: Login::Absent,
            ..claude_max.identity.clone()
        },
        ..claude_max
    };
    assert_eq!(
        envai::ui::listing::tag(&signed_out),
        "Claude",
        "no plan shown without a login"
    );
    let codex = Profile {
        agent: CODEX,
        ..profile
    };
    assert_eq!(envai::ui::listing::tag(&codex), "Codex");
    assert!(
        envai::ui::listing::details(&codex, Path::new("/")).is_empty(),
        "said once, on its badge"
    );
    let planned = Profile {
        identity: Identity {
            plan: Some("Plus".into()),
            ..codex.identity.clone()
        },
        ..codex
    };
    assert_eq!(
        envai::ui::listing::tag(&planned),
        "Codex Plus",
        "the agent, then its plan"
    );
}
