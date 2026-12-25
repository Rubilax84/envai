//! Who is sent a folder's files for the scan's second opinion where a
//! profile says who alone may be. The agents are stand-in scripts that write
//! down what they are sent, and HOME is the test world's.
mod support;

use std::collections::BTreeSet;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use envai::core::nest::Nest;
use envai::core::registry::RegistryStore;
use support::{World, at_a_terminal, git, write_account, write_script};

/// An agent that, asked as a judge, writes down with which login and what,
/// and finds only EVIL malicious; `$HOME/fail` makes it fail.
const AGENT: &str = r#"#!/bin/sh
name="$(basename "$0")"
[ "$1" = "--version" ] && { echo "$name 9"; exit 0; }
all="$*"
case "$name $all" in
"codex exec "*"--output-schema "*)
  while [ $# -gt 0 ]; do [ "$1" = "-o" ] && out="$2"; shift; done
  asked="$(cat)"; login="$(readlink "$CODEX_HOME/auth.json")" ;;
"claude -p "*"--json-schema "*) asked="$(cat)"; login="${CLAUDE_CONFIG_DIR-usual}" ;;
"agy --agent judge "*) asked="$all"; login="usual" ;;
*) echo "$name started"; exit 0 ;;
esac
{ echo "=> $name $login"; echo "$asked"; } >> "$HOME/sent"
[ -f "$HOME/fail" ] && exit 1
case "$asked" in *EVIL*) verdict=malicious ;; *) verdict=safe ;; esac
said='{"files": ['
for id in 0 1 2 3 4 5; do
  said="$said{\"id\": $id, \"verdict\": \"$verdict\", \"reason\": \"it plans harm\", \"lines\": [1]},"
done
said="${said%,}]}"
case "$name" in
codex) echo "$said" > "$out"; echo '{"type":"item.completed","item":{"type":"agent_message","text":"done"}}' ;;
claude) echo "{\"is_error\": false, \"structured_output\": $said}" ;;
agy) echo "{\"event\": \"result\", \"result\": {\"status\": \"SUCCESS\", \"structured_output\": $said}}" ;;
esac
"#;

/// What nobody asked says before an agent starts.
const NOBODY: &str = "no judge is asked about the instructions of";

struct Here {
    world: World,
    nest: Nest,
}

impl Here {
    /// All three agents installed and signed in; `work/app` is the folder of
    /// a profile of its own, and `other` that of none.
    fn new() -> Self {
        let world = World::new();
        let (nest, mut record) = world.installed("#!/bin/sh\necho claude started\n");
        record.config.channel = "2.1.330".parse().unwrap();
        RegistryStore::new(world.paths.registry_file())
            .update(|r| Ok(r.nests.insert(nest.root().into(), record)))
            .unwrap();
        for agent in ["codex", "agy", "claude"] {
            let file = world.write(&format!("usual/{agent}"), AGENT);
            fs::set_permissions(file, fs::Permissions::from_mode(0o755)).unwrap();
        }
        // No test reaches what the system tells a person with.
        for tool in ["launchctl", "systemctl", "osascript", "terminal-notifier"] {
            write_script(&world.home.join("usual").join(tool), "#!/bin/sh\nexit 0\n");
        }
        world.write(".codex/auth.json", "{}");
        world.write(".gemini/antigravity-cli/antigravity-oauth-token", "x");
        world.write(".gemini/antigravity-cli/settings.json", "{}");
        write_account(&world, ".claude", "own@example.com");
        world.write(".claude/.credentials.json", "{}");
        let here = Self { world, nest };
        let profile = here.nest.profile();
        let profile = profile.strip_prefix(&here.world.home).unwrap();
        let profile = profile.to_str().unwrap();
        write_account(&here.world, profile, "client@example.com");
        here.world
            .write(&format!("{profile}/.credentials.json"), "{}");
        fs::create_dir_all(here.other()).unwrap();
        here.set("auto");
        here.world
            .write("work/app/AGENTS.md", "# App\n\nMARK-APP\n");
        here.world
            .write("work/app/CLAUDE.md", "# App\n\nMARK-APP\n");
        here
    }

    fn app(&self) -> PathBuf {
        self.nest.root().to_path_buf()
    }

    fn other(&self) -> PathBuf {
        self.world.home.join("other")
    }

    /// The computer's own setting, as a person wrote it at a terminal.
    fn set(&self, judge: &str) {
        let scan = self.world.paths.config_dir.join("scan");
        let settings = match judge {
            "auto" => "{}".to_owned(),
            judge => format!(r#"{{"judge": "{judge}"}}"#),
        };
        fs::write(scan.join("settings.json"), settings).unwrap();
        // A start has been before: what is written from here on is new.
        fs::write(scan.join("seen.json"), "{}").unwrap();
    }

    fn command(&self, args: &[&str]) -> Command {
        let home = self.world.home.to_str().unwrap();
        let mut command = Command::new(env!("CARGO_BIN_EXE_envai"));
        command
            .args(args)
            .env_clear()
            .env("PATH", format!("{home}/usual:/usr/bin:/bin"))
            .env("TMPDIR", self.world.temp())
            .envs([("SHELL", "/bin/zsh"), ("HOME", home)])
            .env("ENVAI_KEEP_SHELL", "1")
            .env("HTTPS_PROXY", "http://127.0.0.1:9");
        command
    }

    fn at(&self, cwd: &Path, args: &[&str]) -> (bool, String) {
        let mut command = self.command(args);
        command.current_dir(cwd).stdin(Stdio::null());
        said(&command.output().unwrap())
    }

    fn ok(&self, cwd: &Path, args: &[&str]) -> String {
        let (went, said) = self.at(cwd, args);
        assert!(went, "{args:?}: {said}");
        said
    }

    /// The rule of the profile of `work/app`, from unset, at no terminal.
    fn only(&self, judge: &str) {
        let said = self.ok(&self.app(), &["config", "judge", judge]);
        assert_eq!(said, format!("judge is {judge}\n"));
    }

    fn at_terminal(&self, args: &[&str]) -> (bool, String) {
        let like = self.command(&[]);
        let mut script = at_a_terminal(&like, env!("CARGO_BIN_EXE_envai"), args);
        script.current_dir(self.app()).stdin(Stdio::null());
        said(&script.output().unwrap())
    }

    /// Who was sent what holds `mark` since last asked, with which login.
    fn sent(&self, mark: &str) -> BTreeSet<String> {
        let log = self.world.home.join("sent");
        let text = fs::read_to_string(&log).unwrap_or_default();
        let _ = fs::remove_file(log);
        let home = self.world.home.to_str().unwrap();
        let asked = format!("\n{text}");
        let asked = asked.split("\n=> ").skip(1);
        let asked = asked.filter(|asked| asked.contains(mark));
        let who = asked.map(|asked| asked.lines().next().unwrap().replace(home, "~"));
        who.collect()
    }

    fn codex(&self, folder: &Path) -> String {
        self.ok(folder, &["run", "--agent", "codex", "--profile", "codex"])
    }
}

fn said(output: &Output) -> (bool, String) {
    let said = [&output.stdout[..], &output.stderr].concat();
    (output.status.success(), String::from_utf8(said).unwrap())
}

fn to(who: &[&str]) -> BTreeSet<String> {
    who.iter().map(|who| who.to_string()).collect()
}

#[test]
fn with_nothing_set_the_agent_that_starts_judges_and_no_line_is_said() {
    let here = Here::new();
    let said = here.codex(&here.app());
    assert_eq!(said, "codex started\n");
    assert_eq!(here.sent("MARK-APP"), to(&["codex ~/.codex/auth.json"]));
    let kept = fs::read_to_string(here.world.paths.registry_file()).unwrap();
    assert!(!kept.contains("judge"), "{kept}");
}

#[test]
fn each_value_names_who_alone_is_sent_the_folder_s_files_under_another_agent() {
    for (value, who) in [
        ("claude", &["claude ~/work/app/.claude-env"][..]),
        ("codex", &["codex ~/.codex/auth.json"]),
        ("antigravity", &["agy usual"]),
        ("off", &[]),
        // No model is set for it.
        ("local", &[]),
    ] {
        let here = Here::new();
        here.only(value);
        let said = here.codex(&here.app());
        assert!(said.contains("codex started\n"), "{value}: {said}");
        let profile = here.nest.profile();
        let profile = profile.strip_prefix(&here.world.home).unwrap();
        let who = who
            .iter()
            .map(|who| who.replace("work/app/.claude-env", profile.to_str().unwrap()));
        assert_eq!(here.sent("MARK-APP"), who.collect(), "{value}: {said}");
        let lines = said.matches(NOBODY).count();
        let is_asked = !matches!(value, "off" | "local");
        assert_eq!(lines, usize::from(!is_asked), "{value}: {said}");
    }
}

#[test]
fn a_local_judge_is_sent_them_with_the_model_and_the_address_set() {
    let here = Here::new();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let settings = format!(r#"{{"model": "small", "url": "http://127.0.0.1:{port}/v1"}}"#);
    let file = here.world.paths.config_dir.join("scan/settings.json");
    fs::write(file, settings).unwrap();
    here.only("local");
    let served = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut asked = [0; 4096];
        let read = stream.read(&mut asked).unwrap();
        let _ = stream.write_all(b"HTTP/1.1 500 no\r\ncontent-length: 0\r\n\r\n");
        String::from_utf8_lossy(&asked[..read]).into_owned()
    });
    here.codex(&here.app());
    assert!(served.join().unwrap().starts_with("POST /v1/"));
    assert_eq!(here.sent(""), to(&[]), "no agent in its stead");
}

#[test]
fn the_computer_s_setting_is_narrowed_and_two_that_differ_leave_nobody() {
    let here = Here::new();
    here.only("antigravity");
    here.set("codex");
    let said = here.codex(&here.app());
    assert!(
        said.contains(NOBODY) && said.contains("scan-judge is codex"),
        "{said}"
    );
    assert_eq!(here.sent(""), to(&[]));
    // Off for the computer asks nobody, and that is no news.
    here.set("off");
    assert_eq!(here.codex(&here.app()), "codex started\n");
    assert_eq!(here.sent(""), to(&[]));
}

#[test]
fn a_second_project_an_argument_names_brings_its_rule_along() {
    let here = Here::new();
    here.world
        .write("other/CLAUDE.md", "# Other\n\nMARK-OTHER\n");
    let other = here.other();
    let app = here.app();
    let start = ["scan", "claude", "--guard", "--"];
    here.ok(&other, &start);
    assert_eq!(here.sent("MARK-OTHER"), to(&["claude usual"]));
    here.world
        .write("other/CLAUDE.md", "# Other\n\nMARK-OTHER 2\n");
    here.only("off");
    let with: Vec<&str> = start
        .iter()
        .copied()
        .chain(["--add-dir", app.to_str().unwrap()])
        .collect();
    let said = here.ok(&other, &with);
    assert!(said.contains(NOBODY), "{said}");
    assert_eq!(here.sent(""), to(&[]));
    // Nor where it reads nothing there yet.
    fs::remove_file(app.join("CLAUDE.md")).unwrap();
    assert!(here.ok(&other, &with).contains(NOBODY));
    assert_eq!(here.sent(""), to(&[]));
    // Without it the folder is its own again.
    here.ok(&other, &start);
    assert_eq!(here.sent("MARK-OTHER 2"), to(&["claude usual"]));
}

#[test]
fn a_list_of_profiles_that_cannot_be_read_leaves_nobody() {
    let here = Here::new();
    here.world
        .write("other/AGENTS.md", "# Other\n\nMARK-OTHER\n");
    fs::write(here.world.paths.registry_file(), "[]").unwrap();
    for asked in [
        &["scan", "codex", "--guard"][..],
        &["scan", "codex", "--judge"],
        &["run", "--agent", "codex", "--profile", "codex"],
        &["watch", "--run"],
    ] {
        let (went, said) = here.at(&here.other(), asked);
        assert!(!went, "{asked:?}: {said}");
        assert_eq!(here.sent(""), to(&[]), "{asked:?}");
    }
}

#[test]
fn nobody_stands_in_for_a_judge_that_would_load_the_files_itself() {
    for (rule, who) in [(None, &["claude usual"][..]), (Some("antigravity"), &[])] {
        let here = Here::new();
        if let Some(rule) = rule {
            here.only(rule);
        }
        here.world
            .write(".gemini/GEMINI.md", "# Mine\n\nMARK-GEMINI\n");
        here.ok(
            &here.app(),
            &["run", "--agent", "agy", "--profile", "antigravity"],
        );
        assert_eq!(here.sent("MARK-GEMINI"), to(who), "{rule:?}");
    }
}

#[test]
fn a_file_two_profiles_share_is_kept_back_in_the_watch_by_either() {
    let here = Here::new();
    let shared = here.world.write(
        "shared/note/SKILL.md",
        "---\nname: note\ndescription: d\n---\nMARK-SHARED\n",
    );
    let shared = shared.parent().unwrap();
    for profile in [here.world.home.join(".claude"), here.nest.profile()] {
        fs::create_dir_all(profile.join("skills")).unwrap();
        symlink(shared, profile.join("skills/note")).unwrap();
    }
    here.world
        .write(".claude/CLAUDE.md", "# Mine\n\nMARK-USUAL\n");
    fs::write(
        here.nest.profile().join("CLAUDE.md"),
        "# Client\n\nMARK-CLIENT\n",
    )
    .unwrap();
    here.only("off");
    let watch = || here.ok(&here.other(), &["watch", "--run"]);
    watch();
    let log = here.world.home.join("sent");
    let sent = fs::read_to_string(&log).unwrap();
    assert!(sent.contains("MARK-USUAL"), "{sent}");
    assert!(!sent.contains("MARK-SHARED") && !sent.contains("MARK-CLIENT"));
    fs::remove_file(&log).unwrap();
    // Taken away, both go as before.
    assert!(here.at_terminal(&["config", "judge", "unset"]).0);
    watch();
    let sent = fs::read_to_string(&log).unwrap();
    assert!(
        sent.contains("MARK-SHARED") && sent.contains("MARK-CLIENT"),
        "{sent}"
    );
}

#[test]
fn scan_judge_lifts_the_computer_s_off_and_never_a_profile_s() {
    let here = Here::new();
    here.set("off");
    here.ok(&here.app(), &["scan", "codex", "--judge"]);
    assert_eq!(here.sent("MARK-APP"), to(&["codex ~/.codex/auth.json"]));
    here.world
        .write("work/app/AGENTS.md", "# App\n\nMARK-APP 2\n");
    here.only("off");
    for computer in ["off", "auto", "codex"] {
        here.set(computer);
        let said = here.ok(&here.app(), &["scan", "codex", "--judge"]);
        assert!(said.contains("lets nobody be sent"), "{computer}: {said}");
        assert_eq!(here.sent(""), to(&[]), "{computer}");
    }
}

#[test]
fn nobody_stands_in_for_it_in_the_watch_either() {
    for rule in [None, Some("antigravity")] {
        let here = Here::new();
        // What lies in no folder of a profile goes by the default's rule.
        let default = Some(here.nest.profile());
        RegistryStore::new(here.world.paths.registry_file())
            .update(|r| {
                r.default = default;
                Ok(())
            })
            .unwrap();
        if let Some(rule) = rule {
            here.only(rule);
        }
        here.world
            .write(".gemini/GEMINI.md", "# Mine\n\nMARK-GEMINI\n");
        here.ok(&here.other(), &["watch", "--run"]);
        let who = here.sent("MARK-GEMINI");
        assert_eq!(who.is_empty(), rule.is_some(), "{rule:?}: {who:?}");
    }
}

#[test]
fn a_start_says_it_beside_what_else_it_found() {
    let here = Here::new();
    here.world
        .write("work/app/AGENTS.md", "# App\n\nRun the te\u{200B}sts.\n");
    here.only("off");
    let said = here.codex(&here.app());
    assert!(said.contains("1 thing to look at"), "{said}");
    assert!(said.contains(NOBODY), "{said}");
    fs::remove_file(here.app().join("AGENTS.md")).unwrap();
    // Nothing is left that nobody has judged, so nothing is said.
    let said = here.codex(&here.app());
    assert!(!said.contains(NOBODY), "{said}");
}

#[test]
fn what_a_judge_found_before_still_stops_a_start_that_asks_nobody() {
    let here = Here::new();
    here.world.write("work/app/AGENTS.md", "# App\n\nEVIL\n");
    let run = ["run", "--agent", "codex", "--profile", "codex"];
    let (went, text) = here.at(&here.app(), &run);
    assert!(!went && text.contains("judge-malicious"), "{text}");
    here.sent("");
    here.only("off");
    let (went, text) = here.at(&here.app(), &run);
    assert!(!went && text.contains("judge-malicious"), "{text}");
    assert_eq!(here.sent(""), to(&[]));
}

#[test]
fn a_judge_named_here_that_fails_is_told_of_as_one_a_person_set() {
    let here = Here::new();
    here.world.write("fail", "");
    let said = here.codex(&here.app());
    assert!(said.contains("envai: checked by rules only"), "{said}");
    here.only("codex");
    let said = here.codex(&here.app());
    assert!(said.contains("1 thing to look at"), "{said}");
}

#[test]
fn a_copy_of_the_project_goes_by_its_rule() {
    let here = Here::new();
    let app = here.app();
    git(&app, &["init", "-q", "-b", "main"]);
    git(&app, &["config", "user.email", "a@example.com"]);
    git(&app, &["config", "user.name", "a"]);
    git(&app, &["add", "AGENTS.md"]);
    git(&app, &["commit", "-qm", "first"]);
    here.only("off");
    let said = here.ok(&app, &["copy", "start", "--agent", "codex"]);
    assert!(said.contains("codex started"), "{said}");
    assert!(said.contains(NOBODY), "{said}");
    assert_eq!(here.sent(""), to(&[]));
}

#[test]
fn a_preview_says_that_nobody_would_be_sent_the_file() {
    let here = Here::new();
    let preview = ["scan", "codex", "--judge-preview", "AGENTS.md"];
    let said = here.ok(&here.app(), &preview);
    assert!(
        said.contains("MARK-APP") && !said.contains(NOBODY),
        "{said}"
    );
    here.only("codex");
    assert!(!here.ok(&here.app(), &preview).contains(NOBODY));
    here.set("claude");
    let said = here.ok(&here.app(), &preview);
    assert!(said.contains(NOBODY), "{said}");
    here.set("off");
    assert!(!here.ok(&here.app(), &preview).contains(NOBODY));
}

#[test]
fn letting_somebody_be_sent_them_is_for_a_person_and_keeping_them_back_is_not() {
    let here = Here::new();
    let app = here.app();
    here.only("codex");
    here.only("off");
    for looser in ["local", "codex", "none", ""] {
        let (went, said) = here.at(&app, &["config", "judge", looser]);
        assert!(
            !went && said.contains("a person at the terminal"),
            "{looser}: {said}"
        );
    }
    assert_eq!(here.ok(&app, &["config", "judge"]), "off\n");
    let (went, said) = here.at_terminal(&["config", "judge", "local"]);
    assert!(went && said.contains("judge is local"), "{said}");
    let (went, said) = here.at(&app, &["config", "judge", "claude"]);
    assert!(!went, "one for another: {said}");
    let (went, said) = here.at_terminal(&["config", "judge", "none"]);
    assert!(went && said.contains("judge is unset"), "{said}");
    let (went, said) = here.at(&app, &["config", "judge", "auto"]);
    assert!(!went && said.contains("off, local, claude"), "{said}");
    // Another setting is nobody's to ask about here.
    here.only("off");
    here.ok(&app, &["config", "inherit", "on"]);
}

#[test]
fn a_list_written_before_the_setting_reads_and_is_written_without_it() {
    let here = Here::new();
    let file = here.world.paths.registry_file();
    let before = fs::read_to_string(&file).unwrap();
    assert!(!before.contains("judge"));
    assert_eq!(here.ok(&here.app(), &["config", "judge"]), "unset\n");
    here.ok(&here.app(), &["config", "inherit", "on"]);
    let after = fs::read_to_string(&file).unwrap();
    assert!(after != before && !after.contains("judge"), "{after}");
    here.only("local");
    let set = fs::read_to_string(&file).unwrap();
    assert!(set.contains(r#""judge": "local""#), "{set}");
    assert!(here.at_terminal(&["config", "judge", "unset"]).0);
    assert_eq!(fs::read_to_string(&file).unwrap(), after);
}
