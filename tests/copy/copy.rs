//! `envai copy` as a person uses it: an agent started in a copy, what it
//! changed shown, taken at a terminal and dropped. The agents are stand-in
//! scripts, never the real ones, and HOME is the test world's.

use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::support::cli::{Cli, said};
use crate::support::{at_a_terminal, git, write_script};
use envai::core::registry::RegistryStore;

/// Writes down where it runs and with what, and does what `$HOME/work` says.
const WORKER: &str = r#"#!/bin/sh
echo "$(basename "$0")|$(pwd)|$*" >> "$HOME/calls"
if [ -f "$HOME/todo" ]; then . "$HOME/todo"; fi
"#;

struct Here {
    cli: Cli,
    root: PathBuf,
}

impl Here {
    fn new() -> Self {
        let cli = Cli::new();
        for agent in ["codex", "agy", "claude"] {
            let file = cli.world.write(&format!("usual/{agent}"), WORKER);
            fs::set_permissions(file, fs::Permissions::from_mode(0o755)).unwrap();
        }
        cli.world.write(".codex/config.toml", "");
        let root = cli.world.root();
        git(&root, &["init", "-q", "-b", "main"]);
        git(&root, &["config", "user.email", "a@example.com"]);
        git(&root, &["config", "user.name", "a"]);
        fs::create_dir_all(root.join("sub")).unwrap();
        fs::write(root.join("sub/a.txt"), "one\n").unwrap();
        git(&root, &["add", "."]);
        git(&root, &["commit", "-qm", "first"]);
        Self { cli, root }
    }

    fn todo(&self, script: &str) {
        self.cli.world.write("todo", script);
    }

    fn run(&self, folder: &Path, args: &[&str]) -> (bool, String) {
        let mut command = self.cli.envai(args);
        command.env("TMPDIR", self.cli.world.temp());
        said(&command.current_dir(folder).output().unwrap())
    }

    fn ok(&self, args: &[&str]) -> String {
        let (good, text) = self.run(&self.root, args);
        assert!(good, "{args:?}: {text}");
        text
    }

    fn fails(&self, args: &[&str]) -> String {
        let (good, text) = self.run(&self.root, args);
        assert!(!good, "{args:?}: {text}");
        text
    }

    /// A copy made by a codex that does `script`.
    fn worked(&self, script: &str) -> String {
        self.todo(script);
        self.ok(&["copy", "start", "--agent", "codex"])
    }

    /// At a terminal, answering with `keys`.
    fn at_terminal(&self, args: &[&str], keys: &str) -> (bool, String) {
        let like = self.cli.envai(&[]);
        let mut script = at_a_terminal(&like, env!("CARGO_BIN_EXE_envai"), args);
        let mut child = script
            .current_dir(&self.root)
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

    fn calls(&self) -> Vec<String> {
        self.cli.calls(&self.cli.world.home)
    }

    fn copy(&self, name: &str) -> PathBuf {
        self.cli.world.paths.copies_dir.join(name)
    }

    fn has(&self, path: &str) -> Option<String> {
        fs::read_to_string(self.root.join(path)).ok()
    }
}

#[test]
fn an_agent_works_in_the_copy_and_the_project_stays_as_it_was() {
    let here = Here::new();
    here.todo("echo two > a.txt; echo new > b.txt");
    let args = ["copy", "start", "--agent", "codex", "--", "exec", "do it"];
    let (good, text) = here.run(&here.root.join("sub"), &args);
    assert!(good, "{text}");
    assert_eq!(here.has("sub/a.txt").unwrap(), "one\n");
    assert_eq!(here.has("sub/b.txt"), None);
    let calls = here.calls();
    let call = calls.last().unwrap();
    assert!(
        call.starts_with("codex|~/.local/share/envai/copies/app/sub|-c "),
        "{call}"
    );
    assert!(call.contains(r#"sandbox_mode="workspace-write""#), "{call}");
    assert!(call.contains(r#""~/work/app"="deny""#), "{call}");
    assert!(call.ends_with("exec do it"), "{call}");
    for word in [
        "2 files changed",
        "envai copy diff app",
        "envai copy take app",
    ] {
        assert!(text.contains(word), "{word}: {text}");
    }
}

#[test]
fn each_agent_is_told_as_it_can_be_kept() {
    let here = Here::new();
    let text = here.ok(&["copy", "start", "--agent", "agy"]);
    assert!(text.contains("envai cannot keep it there"), "{text}");
    assert!(text.contains("nothing changed in the copy app"), "{text}");
    let calls = here.calls();
    assert!(calls.last().unwrap().ends_with("|--sandbox"), "{calls:?}");
    let text = here.ok(&["copy", "start"]);
    assert!(
        text.contains("Claude changes files only in the copy"),
        "{text}"
    );
    let calls = here.calls();
    let call = calls.last().unwrap();
    assert!(
        call.contains("blockWritesOutsideWorkingDirectories"),
        "{call}"
    );
    assert!(call.contains(r#""denyRead":["~/work/app"]"#), "{call}");
}

#[test]
fn a_profile_of_envais_own_starts_in_the_copy_kept_as_well() {
    let here = Here::new();
    let home = here.cli.made_as(
        "work",
        "#!/bin/sh\necho \"$*\" >> \"$CLAUDE_CONFIG_DIR/../calls\"\n",
    );
    let nest = home.parent().unwrap().to_path_buf();
    let profile = home;
    here.ok(&["copy", "start", "--profile", "work", "--", "-p", "hi"]);
    let calls = here.cli.calls(&nest);
    let call = calls.last().expect("the profile's Claude ran");
    assert!(call.ends_with("-p hi"), "{call}");
    let home = here.cli.world.home.to_str().unwrap();
    let file = call.split(' ').nth(1).unwrap().replacen('~', home, 1);
    let settings: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(file).unwrap()).unwrap();
    let (permissions, sandbox) = (&settings["permissions"], &settings["sandbox"]);
    assert_eq!(permissions["blockWritesOutsideWorkingDirectories"], true);
    assert_eq!(permissions["blockReadsOutsideWorkingDirectories"], true);
    assert_eq!(sandbox["enabled"], true);
    assert_eq!(sandbox["allowUnsandboxedCommands"], false);
    let has = |list: &str, path: &Path| {
        let list = sandbox["filesystem"][list].as_array().unwrap();
        list.iter().any(|one| one == path.to_str().unwrap())
    };
    // Beside the rules that every profile has, not in their place.
    let rules = permissions["deny"].as_array().unwrap();
    let root = here.root.to_str().unwrap();
    for rule in [
        format!("Read(/{root}/**)"),
        format!("Edit(/{root}/**)"),
        format!("Read(/{}/.claude.json)", profile.to_str().unwrap()),
    ] {
        assert!(rules.contains(&rule.clone().into()), "{rule}: {settings}");
    }
    assert!(has("denyRead", &here.root), "{settings}");
    assert!(has("denyWrite", &here.root), "{settings}");
    assert!(has("allowWrite", &here.copy("app")), "{settings}");
    let text = here.ok(&["copy", "list"]);
    assert!(
        text.contains("Claude as work, made under a minute"),
        "{text}"
    );
}

#[test]
fn a_copy_that_lies_in_its_project_is_told_to_be_less_apart() {
    let here = Here::new();
    let local = here.cli.world.home.join(".local");
    fs::create_dir_all(&local).unwrap();
    git(&local, &["init", "-q", "-b", "main"]);
    let (good, text) = here.run(&local, &["copy", "start"]);
    assert!(
        good && text.contains("the copy lies in your project"),
        "{text}"
    );
    assert!(!text.contains("cannot read your project"), "{text}");
}

#[test]
fn settings_of_the_project_that_open_more_are_told() {
    let here = Here::new();
    let text = r#"{"permissions": {"additionalDirectories": ["/opt/x"]}}"#;
    fs::create_dir_all(here.root.join(".claude")).unwrap();
    fs::write(here.root.join(".claude/settings.json"), text).unwrap();
    let text = here.ok(&["copy", "start"]);
    assert!(text.contains("settings open more"), "{text}");
    let text = r#"{"sandbox": {"network": {"allowUnixSockets": ["/run/x"]}}}"#;
    fs::write(here.root.join(".claude/settings.json"), text).unwrap();
    let text = here.ok(&["copy", "start"]);
    assert!(text.contains("allowUnixSockets"), "{text}");
}

#[test]
fn what_cannot_be_copied_or_started_is_refused_before_a_copy_is_made() {
    let here = Here::new();
    let world = &here.cli.world;
    let start = ["copy", "start", "--agent", "codex"];
    let bare = world.home.join("work");
    let (good, text) = here.run(Path::new("/usr"), &start);
    assert!(!good && text.contains("only a git repository"), "{text}");
    let loose = ["copy", "start", "--agent", "codex", "--", "--yolo"];
    assert!(here.fails(&loose).contains("--yolo could let Codex out"));
    let nobody = ["copy", "start", "--profile", "nobody"];
    assert!(here.fails(&nobody).contains("no profile 'nobody'"));
    git(&world.home, &["init", "-q"]);
    let (good, text) = here.run(&bare, &start);
    assert!(
        !good && text.contains("holds everything you have"),
        "{text}"
    );
    assert!(here.calls().is_empty());
    assert!(here.ok(&["copy", "list"]).contains("no copies"));
}

#[test]
fn a_login_kept_in_the_folder_itself_does_not_start_in_a_copy() {
    let here = Here::new();
    let world = &here.cli.world;
    let (nest, record) = world.installed("#!/bin/sh\n");
    RegistryStore::new(world.paths.registry_file())
        .update(|r| Ok(r.nests.insert(nest.root().into(), record)))
        .unwrap();
    let text = here.fails(&["copy", "start"]);
    assert!(text.contains("works in no other"), "{text}");
}

#[test]
fn a_strict_folder_lets_only_its_own_claude_into_a_copy() {
    let here = Here::new();
    here.cli.made("work");
    here.cli.made("other");
    here.ok(&["use", "work"]);
    here.ok(&["config", "strict", "on"]);
    for args in [
        &["copy", "start", "--agent", "codex"][..],
        &["copy", "start", "--profile", "other"],
    ] {
        let text = here.fails(args);
        assert!(text.contains("is strict: in a copy of it only"), "{text}");
    }
    let text = here.fails(&["copy", "start"]);
    assert!(
        text.contains("these do not hold"),
        "its own is asked: {text}"
    );
}

#[test]
fn an_agent_that_fails_is_told_by_the_same_code_and_its_work_is_kept() {
    let here = Here::new();
    here.todo("echo x > new; exit 7");
    let mut command = here.cli.envai(&["copy", "start", "--agent", "codex"]);
    let output = command.output().unwrap();
    assert_eq!(output.status.code(), Some(7));
    assert!(said(&output).1.contains("1 file changed"));
}

#[test]
fn a_copy_is_opened_again_and_refuses_what_would_let_its_agent_out() {
    let here = Here::new();
    here.worked("");
    for verb in ["open", "diff", "take", "drop"] {
        let offered = here.ok(&["complete", "--", "copy", verb, "a"]);
        assert_eq!(offered.trim(), "app", "{verb}");
    }
    here.calls();
    here.ok(&["copy", "open", "--", "resume"]);
    let calls = here.calls();
    assert!(calls.last().unwrap().contains("copies/app|"), "{calls:?}");
    assert!(
        here.fails(&["copy", "open", "app", "--", "--add-dir", "/"])
            .contains("--add-dir")
    );
    let elsewhere = here.fails(&["copy", "open", "app", "--", "--cloud"]);
    assert!(elsewhere.contains("--cloud"), "{elsewhere}");
    fs::remove_dir_all(here.copy("app")).unwrap();
    assert!(here.fails(&["copy", "open"]).contains("is gone"));
    assert!(here.ok(&["copy", "list"]).contains("its folder is gone"));
    assert!(here.calls().is_empty());
}

#[test]
fn a_diff_marks_what_runs_by_itself_and_hides_nothing() {
    let here = Here::new();
    here.worked(concat!(
        "echo two > sub/a.txt; echo {} > package.json; echo x > CLAUDE.md; ",
        "printf 'a\\033[8mb\\tc\\n' > odd; rm -f \"$(printf 'n\\033')\"; ",
        "echo x > \"$(printf 'n\\033[2K')\"; mkdir in; git -C in init -q; echo x > in/f"
    ));
    let text = here.ok(&["copy", "diff"]);
    assert!(text.contains("changed  sub/a.txt\n"), "{text}");
    assert!(
        text.contains("new      package.json  (runs by itself"),
        "{text}"
    );
    assert!(
        text.contains("CLAUDE.md  (an agent or an editor starts from it)"),
        "{text}"
    );
    assert!(text.contains("repositories of their own: in/"), "{text}");
    assert!(text.contains("-one\n+two"), "{text}");
    assert!(
        !text.contains('\u{1b}') && text.contains("b\tc"),
        "{text:?}"
    );
    let text = here.ok(&["copy", "diff", "app", "--only", "sub"]);
    assert!(
        text.contains("+two") && !text.contains("package.json"),
        "{text}"
    );
    let text = here.fails(&["copy", "diff", "--only", "su"]);
    assert!(text.contains("nothing changed at su"), "{text}");
}

#[test]
fn only_a_person_at_a_terminal_takes() {
    let here = Here::new();
    here.worked("echo two > sub/a.txt");
    assert!(here.fails(&["copy", "take"]).contains("taken by a person"));
    assert_eq!(here.has("sub/a.txt").unwrap(), "one\n");
    here.ok(&["copy", "diff"]);
    here.at_terminal(&["copy", "diff", "--only", "sub"], "");
    let (_, text) = here.at_terminal(&["copy", "take"], "n");
    assert!(text.contains("You have not looked at this"), "{text}");
    assert!(text.contains("Nothing was changed"), "{text}");
    assert_eq!(here.has("sub/a.txt").unwrap(), "one\n");
    let (good, text) = here.at_terminal(&["copy", "diff"], "");
    assert!(good, "{text}");
    let (good, text) = here.at_terminal(&["copy", "take"], "y");
    assert!(good && text.contains("1 file taken into"), "{text}");
    assert!(!text.contains("You have not looked"), "{text}");
    assert_eq!(here.has("sub/a.txt").unwrap(), "two\n");
    let (good, text) = here.at_terminal(&["copy", "take"], "");
    assert!(good && text.contains("nothing to take"), "{text}");
}

#[test]
fn a_change_of_both_stops_the_take_until_files_are_named() {
    let here = Here::new();
    here.worked("echo two > sub/a.txt; echo x > b; ln -s /etc/hosts far");
    fs::write(here.root.join("sub/a.txt"), "mine\n").unwrap();
    let (good, text) = here.at_terminal(&["copy", "take"], "y");
    assert!(!good && text.contains("nothing was taken"), "{text}");
    assert!(
        text.contains("Changed in your project too since the copy: sub/a.txt."),
        "{text}"
    );
    assert!(text.contains("envai does not take: far."), "{text}");
    assert_eq!(here.has("b"), None);
    let (good, text) = here.at_terminal(&["copy", "take", "--only", "b"], "y");
    assert!(good, "{text}");
    assert_eq!(here.has("b").unwrap(), "x\n");
    assert_eq!(here.has("sub/a.txt").unwrap(), "mine\n");
}

#[test]
fn what_the_project_has_already_is_no_change_after_a_take() {
    let here = Here::new();
    here.worked("echo two > sub/a.txt; echo x > b");
    fs::write(here.root.join("b"), "x\n").unwrap();
    let text = here.ok(&["copy", "diff"]);
    assert!(text.contains("b  (your project has it already)"), "{text}");
    let (good, text) = here.at_terminal(&["copy", "take"], "y");
    assert!(good && text.contains("1 file taken into"), "{text}");
    assert!(
        here.ok(&["copy", "diff"])
            .contains("Nothing changed in the copy")
    );
}

#[test]
fn a_copy_is_dropped_into_the_trash_once_a_person_agrees() {
    let here = Here::new();
    here.worked("echo two > sub/a.txt");
    assert!(here.fails(&["copy", "drop"]).contains("--yes"));
    let (good, text) = here.at_terminal(&["copy", "drop"], "n");
    assert!(
        good && text.contains("1 file changed in it and not taken"),
        "{text}"
    );
    assert!(here.copy("app").is_dir());
    let text = here.ok(&["copy", "drop", "app", "--yes"]);
    assert!(text.contains("is in the Trash"), "{text}");
    assert!(here.cli.world.trashed("app").join("sub/a.txt").is_file());
    here.worked("");
    let (_, text) = here.at_terminal(&["copy", "drop"], "n");
    assert!(text.contains("Move the copy app to the Trash?"), "{text}");
    fs::remove_dir_all(here.copy("app")).unwrap();
    let (_, text) = here.at_terminal(&["copy", "drop"], "y");
    assert!(
        text.contains("cannot be told") && text.contains("already gone"),
        "{text}"
    );
    assert!(here.ok(&["copy", "list"]).contains("no copies"));
}

#[test]
fn a_copy_an_earlier_start_left_half_made_goes_and_a_strange_folder_stays() {
    let here = Here::new();
    let paths = &here.cli.world.paths;
    let name = here.root.file_name().unwrap().to_str().unwrap();
    let (half, kept) = (paths.copies_dir.join(name), paths.copies_kept_dir());
    let mine = paths.copies_dir.join("mine");
    for dir in [&half, &mine, &kept.join(name)] {
        fs::create_dir_all(dir).unwrap();
    }
    fs::write(half.join("part"), "").unwrap();
    fs::write(kept.join(format!(".making-{name}")), "").unwrap();
    let listed = here.ok(&["copy", "list"]);
    assert!(
        listed.contains("mine is no copy envai knows of"),
        "{listed}"
    );
    assert!(half.exists() && !listed.contains(&format!("{name} is no")));

    let said = here.ok(&["copy", "start", "--agent", "codex"]);
    let removed = format!("envai: removed the copy {name}, which an earlier start left half made");
    assert!(said.contains(&removed), "{said}");
    assert!(said.contains("mine is no copy envai knows of"), "{said}");
    assert!(
        said.contains(&format!("envai: the copy {name} is in ")),
        "{said}"
    );
    assert!(mine.exists() && half.join("sub/a.txt").exists());
    assert!(!half.join("part").exists());
    assert!(!kept.join(format!(".making-{name}")).exists());
    let said = here.ok(&["copy", "start", "--agent", "codex"]);
    assert!(!said.contains("half made"), "{said}");
}

/// Kills the envai that has it clone, and goes on itself for a while.
const CLONES_ON: &str = r#"#!/bin/sh
case " $* " in
*" clone "*)
    echo $$ > "$HOME/clones"
    kill -KILL $PPID
    exec sleep 60
    ;;
esac
exec /usr/bin/git "$@"
"#;

#[test]
fn a_copy_whose_git_outlives_envai_is_taken_away_only_once_that_git_ends() {
    let here = Here::new();
    let world = &here.cli.world;
    let git = world.home.join("usual/git");
    write_script(&git, CLONES_ON);
    fs::set_permissions(&git, fs::Permissions::from_mode(0o755)).unwrap();
    let start = ["copy", "start", "--agent", "codex"];
    let (good, said) = here.run(&here.root, &start);
    assert!(!good, "{said}");
    let pid = fs::read_to_string(world.home.join("clones")).unwrap();
    fs::remove_file(&git).unwrap();
    let name = here.root.file_name().unwrap().to_str().unwrap();

    let meanwhile = here.ok(&start);
    let kill = |how: &str| {
        let mut kill = Command::new("/bin/kill");
        kill.args([how, pid.trim()]).stderr(Stdio::null());
        kill.status().unwrap().success()
    };
    assert!(kill("-KILL"), "it was still running");
    while kill("-0") {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(!meanwhile.contains("half made"), "{meanwhile}");
    let second = format!("the copy {name}-2 is in ");
    assert!(meanwhile.contains(&second), "{meanwhile}");

    let later = here.ok(&start);
    assert!(
        later.contains(&format!("removed the copy {name},")),
        "{later}"
    );
    assert!(
        later.contains(&format!("the copy {name} is in ")),
        "{later}"
    );
}

#[test]
fn a_copy_that_cannot_be_read_is_listed_with_why() {
    let here = Here::new();
    here.ok(&["copy", "start", "--agent", "codex"]);
    here.ok(&["copy", "start", "--agent", "codex"]);
    let kept = here.cli.world.paths.copies_kept_dir();
    fs::write(kept.join("app/about.json"), "{").unwrap();
    let text = here.ok(&["copy", "list"]);
    assert!(text.contains("app  cannot read"), "{text}");
    assert!(text.contains("app-2  of "), "{text}");
    here.ok(&["copy", "diff", "app-2"]);
    assert!(here.fails(&["copy", "diff", "app"]).contains("cannot read"));
}
