//! `envai copy start --sealed`: a Claude starts in a copy only where the
//! project is out of its reach; where it is not, nothing is copied, and a copy
//! made before is not opened. The agents are stand-in scripts, and HOME is the
//! test world's.

use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use crate::support::cli::{Cli, said};
use crate::support::git;
use envai::core::config::NestConfig;
use envai::core::registry::RegistryStore;
use envai::core::strictness::Strictness;
use serde_json::Value;

/// Writes down where it runs and with what, and does what `$HOME/todo` says.
const CLAUDE: &str = r#"#!/bin/sh
echo "$(pwd)|$*" >> "$CLAUDE_CONFIG_DIR/../calls"
if [ -f "$CLAUDE_CONFIG_DIR/../todo" ]; then . "$CLAUDE_CONFIG_DIR/../todo"; fi
"#;
const START: [&str; 5] = ["copy", "start", "--sealed", "--profile", "work"];
/// Settings of a project that let its commands talk to other programs.
const SOCKET: &str = r#"{"sandbox": {"network": {"allowUnixSockets": ["/run/x"]}}}"#;

struct Here {
    cli: Cli,
    root: PathBuf,
    profile: PathBuf,
}

impl Here {
    /// A project, and a profile that is wholly strict with nothing open.
    fn new() -> Self {
        let cli = Cli::new();
        cli.world.sandbox_programs("usual");
        let root = cli.world.root();
        repository(&root);
        let profile = cli.made_as("work", CLAUDE);
        let here = Self { cli, root, profile };
        here.config(|config| {
            config.confine = true;
            config.allow_net = Some(Vec::new());
            config.allow_mcp = Some(Vec::new());
            config.strict = Strictness::Whole;
        });
        here
    }

    fn config(&self, how: impl FnOnce(&mut NestConfig)) {
        let store = RegistryStore::new(self.cli.world.paths.registry_file());
        let change = |registry: &mut envai::core::registry::Registry| {
            how(&mut registry.profiles.get_mut(&self.profile).unwrap().config);
            Ok(())
        };
        store.update(change).unwrap();
    }

    fn put(&self, path: &str, text: &str) {
        put(&self.root.join(path), text);
    }

    fn run_in(&self, folder: &Path, args: &[&str]) -> (bool, String) {
        let mut command = self.cli.envai(args);
        command.env("TMPDIR", self.cli.world.temp());
        said(&command.current_dir(folder).output().unwrap())
    }

    fn ok(&self, args: &[&str]) -> String {
        let (good, text) = self.run_in(&self.root, args);
        assert!(good, "{args:?}: {text}");
        text
    }

    /// Refused with every one of `why`, and with no copy, no name taken for
    /// one and no agent started.
    #[track_caller]
    fn refuses_in(&self, folder: &Path, args: &[&str], why: &[&str]) {
        let (good, text) = self.run_in(folder, args);
        assert!(!good, "{text}");
        for why in why {
            assert!(text.contains(why), "{why}: {text}");
        }
        let paths = &self.cli.world.paths;
        for dir in [&paths.copies_dir, &paths.copies_kept_dir()] {
            assert!(!dir.exists(), "{} is there: {text}", dir.display());
        }
        assert!(self.calls().is_empty());
        assert!(self.cli.calls(&self.cli.world.home).is_empty());
    }

    #[track_caller]
    fn refuses(&self, why: &[&str]) {
        self.refuses_in(&self.root, &START, &[why, &["No copy was made. "]].concat());
    }

    /// The copy made before is not opened, and the agent is not started.
    #[track_caller]
    fn stays_shut(&self, why: &[&str]) {
        self.calls();
        let (good, text) = self.run_in(&self.root, &["copy", "open", "app"]);
        assert!(!good, "{text}");
        for why in why {
            assert!(text.contains(why), "{why}: {text}");
        }
        assert!(self.calls().is_empty(), "{text}");
        assert!(!text.contains("changed in the copy"), "{text}");
    }

    /// What the profile's Claude was started with since last asked.
    fn calls(&self) -> Vec<String> {
        self.cli.calls(self.profile.parent().unwrap())
    }

    fn copy(&self, name: &str) -> PathBuf {
        self.cli.world.paths.copies_dir.join(name)
    }

    /// The settings the call was given.
    fn settings(&self, call: &str) -> Value {
        assert_eq!(call.matches("--settings").count(), 1, "{call}");
        let mut words = call
            .split(' ')
            .skip_while(|word| !word.ends_with("--settings"));
        let home = self.cli.world.home.to_str().unwrap();
        let file = words.nth(1).unwrap().replacen('~', home, 1);
        serde_json::from_str(&fs::read_to_string(file).unwrap()).unwrap()
    }
}

fn put(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn repository(root: &Path) {
    fs::create_dir_all(root).unwrap();
    git(root, &["init", "-q", "-b", "main"]);
    git(root, &["config", "user.email", "a@example.com"]);
    git(root, &["config", "user.name", "a"]);
    put(&root.join("sub/a.txt"), "one\n");
    git(root, &["add", "."]);
    git(root, &["commit", "-qm", "first"]);
}

#[test]
fn a_wholly_strict_claude_starts_in_a_sealed_copy_with_its_bounds() {
    let here = Here::new();
    let args = [&START[..], &["--", "-p", "hi"]].concat();
    let (good, text) = here.run_in(&here.root.join("sub"), &args);
    assert!(good, "{text}");
    assert!(text.contains("the copy is sealed"), "{text}");
    let calls = here.calls();
    let call = calls.last().expect("it ran");
    assert!(
        call.starts_with("~/.local/share/envai/copies/app/sub|"),
        "{call}"
    );
    assert!(call.ends_with(" -p hi"), "{call}");

    let settings = here.settings(call);
    let has = |list: &str, path: &Path| {
        let list = settings.pointer(list).and_then(Value::as_array);
        list.unwrap()
            .iter()
            .any(|one| one == path.to_str().unwrap())
    };
    for shut in ["denyRead", "denyWrite"] {
        assert!(
            has(&format!("/sandbox/filesystem/{shut}"), &here.root),
            "{settings}"
        );
    }
    // All of the copy, though it starts in a folder of it.
    let copy = here.copy("app");
    for open in ["allowRead", "allowWrite"] {
        assert!(
            has(&format!("/sandbox/filesystem/{open}"), &copy),
            "{settings}"
        );
    }
    assert!(
        has("/permissions/additionalDirectories", &copy),
        "{settings}"
    );
    assert!(has(
        "/sandbox/filesystem/denyWrite",
        &copy.join(".git/hooks")
    ));
    let rules = "/permissions/deny";
    for tool in ["Read", "Edit"] {
        let rule = format!("{tool}(/{}/**)", here.root.display());
        assert!(has(rules, Path::new(&rule)), "{settings}");
    }
    let hooks = format!("Edit(/{}/**/.git/hooks)", copy.display());
    assert!(has(rules, Path::new(&hooks)), "{settings}");
    assert_eq!(settings["disableAllHooks"], true);
    assert_eq!(settings["sandbox"]["allowUnsandboxedCommands"], false);

    let listed = here.ok(&["copy", "list"]);
    assert!(
        listed.contains("Claude as work, sealed, made under"),
        "{listed}"
    );
}

#[test]
fn a_sealed_copy_is_opened_sealed_again() {
    let here = Here::new();
    here.ok(&START);
    here.calls();
    let text = here.ok(&["copy", "open", "--", "resume"]);
    assert!(text.contains("the copy is sealed"), "{text}");
    let calls = here.calls();
    let call = calls.last().unwrap();
    assert!(call.ends_with(" resume"), "{call}");
    let shut = &here.settings(call)["sandbox"]["filesystem"]["denyRead"];
    let shut = shut.as_array().unwrap();
    assert!(
        shut.contains(&here.root.to_str().unwrap().into()),
        "{shut:?}"
    );
    let loose = ["copy", "open", "app", "--", "--add-dir", "/"];
    let (good, text) = here.run_in(&here.root, &loose);
    assert!(!good && text.contains("--add-dir could let"), "{text}");
}

#[test]
fn the_code_a_sealed_claude_ends_with_is_told_and_its_work_kept() {
    let here = Here::new();
    put(
        &here.profile.parent().unwrap().join("todo"),
        "echo x > new; exit 7",
    );
    let mut command = here.cli.envai(&START);
    let output = command.output().unwrap();
    assert_eq!(output.status.code(), Some(7));
    assert!(said(&output).1.contains("1 file changed"));
}

#[test]
fn a_sealed_claude_that_could_not_start_leaves_its_copy_told_of() {
    let here = Here::new();
    fs::remove_file(here.profile.parent().unwrap().join("bin/claude")).unwrap();
    let (good, text) = here.run_in(&here.root, &START);
    assert!(!good && here.calls().is_empty(), "{text}");
    assert!(text.contains("Drop it: envai copy drop app"), "{text}");
}

#[test]
fn codex_and_antigravity_are_refused_with_why() {
    let here = Here::new();
    for (agent, why) in [
        ("codex", "cannot wall Codex yet"),
        ("agy", "cannot wall Antigravity yet"),
    ] {
        let args = ["copy", "start", "--sealed", "--agent", agent];
        here.refuses_in(&here.root, &args, &["only Claude starts", why]);
    }
}

#[test]
fn the_usual_claude_is_refused_for_it_has_no_walls() {
    let here = Here::new();
    let usual = here.cli.world.home.join(".claude");
    put(&usual.join("settings.json"), "{}");
    let args = ["copy", "start", "--sealed"];
    here.refuses_in(&here.root, &args, &["is your usual Claude", "--profile"]);
}

#[test]
fn each_thing_that_does_not_hold_is_named_with_what_mends_it() {
    let set = "envai config --profile work";
    let of = |how: fn(&mut NestConfig), why: &[&str]| {
        let here = Here::new();
        here.config(how);
        here.refuses(why);
    };
    of(
        |config| config.confine = false,
        &[
            "files walled: envai puts no walls",
            &format!("{set} confine on"),
        ],
    );
    of(
        |config| config.allow_net = None,
        &[
            "network closed: allow-net is any",
            &format!("{set} allow-net <sites>"),
        ],
    );
    of(
        |config| config.allow_mcp = None,
        &[
            "MCP servers: allow-mcp is any",
            &format!("{set} allow-mcp none"),
        ],
    );
    for strict in [Strictness::Off, Strictness::On] {
        let here = Here::new();
        here.config(|config| config.strict = strict);
        here.refuses(&["hooks: only strict whole", &format!("{set} strict whole")]);
    }
    of(
        |config| config.args = vec!["--plugin-dir".into(), "/x".into()],
        &[
            "helper programs: --plugin-dir",
            "Take out what is named above",
        ],
    );
    of(
        |config| config.args = vec!["--add-dir=/x".into()],
        &["files walled: --add-dir opens more"],
    );
    let here = Here::new();
    let config_dir = here.cli.world.paths.config_dir.clone();
    here.config(|config| config.allow_edit = vec![config_dir]);
    here.refuses(&["envai out of reach: from "]);
    let typed = [&START[..], &["--", "--mcp-config", "x.json"]].concat();
    let here = Here::new();
    here.refuses_in(&here.root, &typed, &["MCP servers: --mcp-config"]);
}

#[test]
fn a_folder_that_is_open_and_touches_the_project_is_named_by_its_setting() {
    type Set = fn(&mut NestConfig, PathBuf);
    let settings: [(Set, &str, &str); 3] = [
        (
            |config, dir| config.base = Some(dir),
            "base opens",
            "envai config --profile work base none",
        ),
        (
            |config, dir| config.allow_read = vec![dir],
            "allow-read opens",
            "envai config --profile work allow-read <the other folders, or none>",
        ),
        (
            |config, dir| config.allow_edit = vec![dir],
            "allow-edit opens",
            "envai config --profile work allow-edit <the other folders, or none>",
        ),
    ];
    for (set, opens, mends) in settings {
        let here = Here::new();
        let holding = here.root.parent().unwrap().to_path_buf();
        here.config(|config| set(config, holding));
        here.refuses(&["your project: ", opens, "which holds it", mends]);
        here.config(|config| set(config, here.root.join("sub")));
        here.refuses(&[opens, "which lies in it", mends]);
        // By its real path, whatever it is called.
        let alias = here.cli.world.home.join("alias");
        symlink(&here.root, &alias).unwrap();
        here.config(|config| set(config, alias));
        here.refuses(&[opens, "which holds it"]);
        let beside = here.cli.world.home.join("beside");
        fs::create_dir(&beside).unwrap();
        here.config(|config| set(config, beside));
        here.ok(&START);
    }
}

#[test]
fn what_the_projects_settings_open_is_found_committed_or_not() {
    let here = Here::new();
    let named = &[
        "network closed: ",
        "allowUnixSockets",
        "app/.claude/settings.json",
    ];
    here.put(".claude/settings.json", SOCKET);
    here.refuses(named);
    git(&here.root, &["add", "."]);
    git(&here.root, &["commit", "-qm", "opens"]);
    here.refuses(named);
    // Those of the folders above the one it starts in count, and its own.
    here.refuses_in(&here.root.join("sub"), &START, named);
    here.put(".claude/settings.json", "{}");
    here.put("sub/.claude/settings.local.json", SOCKET);
    let (sub, own) = (here.root.join("sub"), "sub/.claude/settings.local.json");
    here.refuses_in(&sub, &START, &["allowUnixSockets", own]);
    here.put(
        "sub/.claude/settings.local.json",
        r#"{"apiKeyHelper": "x"}"#,
    );
    here.refuses_in(&sub, &START, &["helper programs: apiKeyHelper"]);
    // One git ignores is not copied, so it opens nothing there.
    here.put(".gitignore", "settings.local.json\n");
    let (good, text) = here.run_in(&sub, &START);
    assert!(good, "{text}");
    assert!(!here.copy("app").join(own).exists());
}

#[test]
fn what_the_profiles_settings_open_is_found_too() {
    let here = Here::new();
    let mach = r#"{"sandbox": {"network": {"allowMachLookup": ["x"]}}}"#;
    put(&here.profile.join("settings.json"), mach);
    here.refuses(&["network closed: ", "allowMachLookup"]);
}

#[test]
fn text_of_the_project_in_a_refusal_cannot_change_the_terminal() {
    let here = Here::new();
    let rule = r#"{"permissions": {"allow": ["Read(//x\u001b[2J/**)"]}}"#;
    here.put(".claude/settings.json", rule);
    let (good, text) = here.run_in(&here.root, &START);
    assert!(!good && text.contains("allows Read("), "{text}");
    assert!(!text.contains('\u{1b}'), "{text:?}");
}

#[test]
fn a_linked_worktree_is_refused_for_its_commits_lie_elsewhere() {
    let here = Here::new();
    let tree = here.cli.world.home.join("tree");
    let added = ["worktree", "add", "-q", tree.to_str().unwrap()];
    git(&here.root, &added);
    here.refuses_in(&tree, &START, &["is a linked worktree", "another folder"]);
}

#[test]
fn a_project_that_holds_what_builds_read_or_the_copies_is_refused() {
    let here = Here::new();
    here.put("git/config", "");
    let link = here.cli.world.home.join(".gitconfig");
    symlink(here.root.join("git/config"), link).unwrap();
    here.refuses(&["the walls leave", ".gitconfig open, which lies in it"]);
    let here = Here::new();
    let local = here.cli.world.home.join(".local");
    repository(&local);
    here.refuses_in(&local, &START, &["copies/local open", "lies in it"]);
}

#[test]
fn a_sealed_copy_whose_settings_were_loosened_is_not_opened() {
    let here = Here::new();
    here.ok(&START);
    let holding = here.root.parent().unwrap().to_path_buf();
    here.config(|config| config.allow_read = vec![holding]);
    here.stays_shut(&["allow-read opens", "Nothing was started"]);
    here.config(|config| {
        config.allow_read = Vec::new();
        config.strict = Strictness::On;
    });
    here.stays_shut(&["only strict whole", "strict whole"]);
    here.config(|config| config.strict = Strictness::Whole);
    let settings = here.copy("app").join(".claude/settings.json");
    put(&settings, SOCKET);
    here.stays_shut(&["allowUnixSockets", "copies/app/.claude/settings.json"]);
    fs::remove_file(settings).unwrap();
    here.ok(&["copy", "open", "app"]);
    assert_eq!(here.calls().len(), 1);
}

#[test]
fn a_sealed_copy_whose_project_went_elsewhere_is_not_opened() {
    let here = Here::new();
    here.ok(&START);
    let moved = here.root.with_file_name("moved");
    fs::rename(&here.root, &moved).unwrap();
    fs::create_dir_all(here.root.parent().unwrap().join("other")).unwrap();
    let other = here.root.with_file_name("other");
    let shut = |why: &str| {
        here.calls();
        let (good, text) = here.run_in(&other, &["copy", "open", "app"]);
        assert!(!good && text.contains(why), "{text}");
        assert!(here.calls().is_empty(), "{text}");
    };
    shut("your project: it is no longer at ");
    symlink(&moved, &here.root).unwrap();
    shut("your project: it is no longer at ");
    fs::remove_file(&here.root).unwrap();
    fs::rename(&moved, &here.root).unwrap();
    here.ok(&["copy", "open", "app"]);
}

#[test]
fn a_record_of_a_start_elsewhere_or_of_another_agent_opens_nothing() {
    let here = Here::new();
    here.ok(&START);
    let kept = here.cli.world.paths.copies_kept_dir();
    let file = kept.join("app/about.json");
    let about: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    let with = |key: &str, value: &str| {
        let mut about = about.clone();
        about[key] = value.into();
        fs::write(&file, about.to_string()).unwrap();
    };
    with("inside", here.root.to_str().unwrap());
    here.stays_shut(&["the folder of the copy is gone"]);
    with("agent", "codex");
    here.stays_shut(&["only Claude starts in a sealed copy"]);
}

#[test]
fn a_copy_that_was_not_made_sealed_is_opened_as_before() {
    let here = Here::new();
    here.config(|config| config.strict = Strictness::Off);
    let text = here.ok(&["copy", "start", "--profile", "work"]);
    assert!(!text.contains("sealed"), "{text}");
    let file = here
        .cli
        .world
        .paths
        .copies_kept_dir()
        .join("app/about.json");
    let about = fs::read_to_string(&file).unwrap();
    assert!(
        !about.contains("sealed"),
        "as an older envai wrote it: {about}"
    );
    here.calls();
    let text = here.ok(&["copy", "open", "app"]);
    assert!(
        text.contains("MCP servers and hooks are not held"),
        "{text}"
    );
    assert_eq!(here.calls().len(), 1);
    assert!(!here.ok(&["copy", "list"]).contains("sealed"));
}

#[test]
fn a_wholly_strict_claude_is_told_of_the_flag_before_there_is_a_copy() {
    let here = Here::new();
    let unsealed = ["copy", "start", "--profile", "work"];
    let why = [
        "work is strict whole",
        "envai copy start --sealed --profile work",
    ];
    here.refuses_in(&here.root, &unsealed, &why);

    // One that became so after its copy was made is told the same.
    here.config(|config| config.strict = Strictness::On);
    here.ok(&unsealed);
    here.config(|config| config.strict = Strictness::Whole);
    here.stays_shut(&why);
}
